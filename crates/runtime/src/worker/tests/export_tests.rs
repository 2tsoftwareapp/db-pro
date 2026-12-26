use std::path::Path;

use db_pro_core::application::result_export::ExportFormat;
use db_pro_core::domain::connection::{ConnectionConfig, DriverType, SslMode};

use super::*;

const COUNT_TO: &str = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ";

fn sqlite_config(database: &Path) -> ConnectionConfig {
    ConnectionConfig {
        name: "shop".to_owned(),
        host: String::new(),
        port: 0,
        database: database.display().to_string(),
        username: String::new(),
        driver: DriverType::SQLite,
        ssl_mode: SslMode::Disable,
        ssh_tunnel: None,
        ssh_profile_id: None,
        ssl_root_cert_path: None,
        ssl_client_cert_path: None,
        ssl_client_key_path: None,
        query_timeout_ms: 30_000,
        max_rows: 100,
        color: None,
        tags: Vec::new(),
        group: None,
        favorite: false,
        environment: Default::default(),
        readonly: false,
        create_if_missing: true,
        mongo: None,
    }
}

async fn next_event(events: &mut mpsc::Receiver<RuntimeEvent>) -> RuntimeEvent {
    tokio::time::timeout(Duration::from_secs(20), events.recv())
        .await
        .expect("an event in time")
        .expect("worker should stay open")
}

/// Skips progress reports.
async fn export_end(events: &mut mpsc::Receiver<RuntimeEvent>) -> RuntimeEvent {
    loop {
        let event = next_event(events).await;
        if !matches!(event, RuntimeEvent::ExportProgress { .. }) {
            return event;
        }
    }
}

fn export(id: u64, connection_id: &str, rows: &str, path: &Path) -> RuntimeCommand {
    RuntimeCommand::ExportRows {
        request_id: RuntimeRequestId(id),
        connection_id: connection_id.to_owned(),
        source: ExportSource::Query {
            sql: format!("{COUNT_TO}{rows}) SELECT i FROM n"),
            params: Vec::new(),
            schema: None,
        },
        settings: Box::new(ExportSettings::new(ExportFormat::Csv, "n", DriverType::SQLite)),
        path: path.to_path_buf(),
        replace: false,
    }
}

#[tokio::test]
async fn an_export_writes_past_the_row_cap_and_a_stopped_one_leaves_no_file() {
    let folder = std::env::temp_dir().join(format!("db-pro-export-{}", uuid::Uuid::new_v4()));
    let output = folder.join("out");
    std::fs::create_dir_all(&output).expect("folders");
    let runtime = DbProRuntime::new(&folder).await.expect("runtime");
    let config = sqlite_config(&folder.join("shop.sqlite"));
    let summary = runtime.connection_api().create(config, "").await.expect("connection");
    let (commands, mut events) = spawn_worker(runtime, 8);
    next_event(&mut events).await;
    let connect = RuntimeCommand::Connect {
        request_id: RuntimeRequestId(1),
        connection_id: summary.id.clone(),
    };
    commands.send(connect).await.expect("send");
    assert!(matches!(next_event(&mut events).await, RuntimeEvent::Connected { .. }));

    let complete = output.join("complete.csv");
    let command = export(2, &summary.id, "2500", &complete);
    commands.send(command).await.expect("send");
    let end = export_end(&mut events).await;
    assert!(
        matches!(
            end,
            RuntimeEvent::ExportCompleted {
                request_id: RuntimeRequestId(2),
                rows: 2_500,
                ..
            }
        ),
        "{end:?}"
    );
    assert_eq!(std::fs::read_to_string(&complete).expect("file").lines().count(), 2_501);

    // The same file again, without leave to replace it.
    commands
        .send(export(3, &summary.id, "5", &complete))
        .await
        .expect("send");
    let end = export_end(&mut events).await;
    assert!(matches!(end, RuntimeEvent::ExportFailed { .. }), "{end:?}");

    commands
        .send(export(4, &summary.id, "9000000000", &output.join("stopped.csv")))
        .await
        .expect("send");
    let progress = next_event(&mut events).await;
    assert!(matches!(progress, RuntimeEvent::ExportProgress { .. }), "{progress:?}");
    let stop = RuntimeCommand::CancelOperation {
        request_id: RuntimeRequestId(4),
    };
    commands.send(stop).await.expect("send");
    loop {
        match export_end(&mut events).await {
            RuntimeEvent::ExportCancelled { request_id } => {
                assert_eq!(request_id, RuntimeRequestId(4));
                break;
            }
            RuntimeEvent::ExportCompleted { .. } | RuntimeEvent::ExportFailed { .. } => {
                panic!("a stopped export must end as cancelled")
            }
            _ => {}
        }
    }
    let left: Vec<_> = std::fs::read_dir(&output).expect("folder").flatten().collect();
    assert_eq!(left.len(), 1, "only the finished file stays: {left:?}");
    std::fs::remove_dir_all(&folder).expect("clean up");
}
