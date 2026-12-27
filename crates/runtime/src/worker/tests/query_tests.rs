//! Cancelling a query, and what history keeps of it.
use std::time::Duration;

use db_pro_core::domain::history::QueryHistoryStatus;

use super::*;

const PATIENCE: Duration = Duration::from_secs(10);
const ENDLESS: &str = "WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n) SELECT count(*) FROM n";

#[tokio::test]
async fn a_run_that_ends_by_itself_needs_no_cancel() {
    let (_cancel, cancelled) = oneshot::channel();
    assert_eq!(run_until_cancelled(async { 7 }, cancelled).await, Some(7));
}

#[tokio::test]
async fn a_cancelled_run_gets_time_to_report_how_it_ended() {
    let (cancel, cancelled) = oneshot::channel();
    cancel.send(()).expect("the receiver is alive");
    let run = async {
        tokio::time::sleep(CANCEL_SETTLE_TIME / 20).await;
        "stopped"
    };
    assert_eq!(run_until_cancelled(run, cancelled).await, Some("stopped"));

    let (cancel, cancelled) = oneshot::channel();
    cancel.send(()).expect("the receiver is alive");
    assert_eq!(run_until_cancelled(std::future::pending::<()>(), cancelled).await, None);
}

#[tokio::test(start_paused = true)]
async fn a_failed_cancel_keeps_waiting_for_the_run_instead_of_giving_up_early() {
    // The sender is dropped without sending: the run must not be cut short by
    // `CANCEL_SETTLE_TIME` just because of that.
    let (cancel, cancelled) = oneshot::channel();
    drop(cancel);
    let run = async {
        tokio::time::sleep(CANCEL_SETTLE_TIME * 2).await;
        "finished late"
    };
    assert_eq!(run_until_cancelled(run, cancelled).await, Some("finished late"));
}

/// Waits for the first event that `pick` accepts.
async fn next<T>(events: &mut mpsc::Receiver<RuntimeEvent>, mut pick: impl FnMut(RuntimeEvent) -> Option<T>) -> T {
    let wait = async {
        loop {
            let event = events.recv().await.expect("the worker should stay open");
            if let Some(found) = pick(event) {
                return found;
            }
        }
    };
    tokio::time::timeout(PATIENCE, wait)
        .await
        .expect("the event should arrive")
}

fn sqlite_config(database: &std::path::Path) -> db_pro_core::domain::connection::ConnectionConfig {
    db_pro_core::domain::connection::ConnectionConfig {
        name: "history".to_owned(),
        host: String::new(),
        port: 0,
        database: database.display().to_string(),
        username: String::new(),
        driver: db_pro_core::domain::connection::DriverType::SQLite,
        ssl_mode: db_pro_core::domain::connection::SslMode::Disable,
        ssh_tunnel: None,
        ssh_profile_id: None,
        ssl_root_cert_path: None,
        ssl_client_cert_path: None,
        ssl_client_key_path: None,
        query_timeout_ms: 30_000,
        max_rows: 500,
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

fn run(request_id: u64, connection_id: &str, sql: &str, source: QuerySource) -> RuntimeCommand {
    RuntimeCommand::ExecuteQuery {
        request_id: RuntimeRequestId(request_id),
        connection_id: connection_id.to_owned(),
        sql: sql.to_owned(),
        params: Vec::new(),
        max_rows: None,
        schema: None,
        session_id: None,
        source,
    }
}

#[tokio::test]
async fn history_keeps_a_stopped_query_and_leaves_out_the_apps_own() {
    let data_dir = temp_data_dir();
    let runtime = DbProRuntime::new(&data_dir).await.expect("runtime should start");
    let connection_id = runtime
        .connection_api()
        .create(sqlite_config(&data_dir.join("history.sqlite")), "")
        .await
        .expect("connection should be saved")
        .id;
    let (commands, mut events) = spawn_worker(runtime, 8);
    let request_id = RuntimeRequestId(1);
    let connect = RuntimeCommand::Connect {
        request_id,
        connection_id: connection_id.clone(),
    };
    commands.send(connect).await.expect("worker is open");
    next(&mut events, |event| {
        matches!(event, RuntimeEvent::Connected { .. }).then_some(())
    })
    .await;

    for (id, sql, source) in [(2, "SELECT 1", QuerySource::Editor), (3, "SELECT 2", QuerySource::App)] {
        commands
            .send(run(id, &connection_id, sql, source))
            .await
            .expect("worker is open");
        next(&mut events, |event| {
            matches!(event, RuntimeEvent::QueryCompleted { .. }).then_some(())
        })
        .await;
    }

    commands
        .send(run(4, &connection_id, ENDLESS, QuerySource::Editor))
        .await
        .expect("worker is open");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let request_id = RuntimeRequestId(4);
    commands
        .send(RuntimeCommand::CancelQuery { request_id })
        .await
        .expect("worker is open");
    next(&mut events, |event| match event {
        RuntimeEvent::QueryCancelled { request_id } => (request_id == RuntimeRequestId(4)).then_some(()),
        RuntimeEvent::QueryFailedDetailed { error, .. } => panic!("expected a cancel, got {error:?}"),
        _ => None,
    })
    .await;

    let load = RuntimeCommand::LoadQueryHistory {
        request_id: RuntimeRequestId(5),
        connection_id,
        limit: 10,
    };
    commands.send(load).await.expect("worker is open");
    let entries = next(&mut events, |event| match event {
        RuntimeEvent::QueryHistoryLoaded { entries, .. } => Some(entries),
        _ => None,
    })
    .await;
    let summary: Vec<_> = entries
        .iter()
        .map(|entry| (entry.sql.as_str(), entry.status, entry.source))
        .collect();
    assert_eq!(
        summary,
        [
            (ENDLESS, QueryHistoryStatus::Cancelled, Some(QuerySource::Editor)),
            ("SELECT 1", QueryHistoryStatus::Success, Some(QuerySource::Editor)),
        ]
    );
    std::fs::remove_dir_all(&data_dir).expect("test data should be removed");
}

fn temp_data_dir() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("db-pro-history-{}", uuid::Uuid::new_v4()))
}

#[tokio::test]
async fn a_refused_cancel_can_be_retried() {
    let data_dir = temp_data_dir();
    let runtime = DbProRuntime::new(&data_dir).await.expect("runtime should start");
    let (event_tx, mut events) = mpsc::channel(4);
    let (completion_tx, _completions) = mpsc::channel(1);
    let worker = Worker::new(runtime, event_tx, completion_tx);
    let request_id = RuntimeRequestId(1);
    let run = QueryRun::new(QuerySource::Editor);
    // No such active connection, so the driver refuses the cancel.
    let inactive = db_pro_core::domain::connection::ConnectionId::new().to_string();
    let _cancelled = worker.register_query_cancellation(request_id, &inactive, &run);

    for _attempt in 0..2 {
        worker.cancel_query(request_id).await;
        next(&mut events, |event| {
            matches!(event, RuntimeEvent::Failed { .. }).then_some(())
        })
        .await;
        assert!(!run.is_cancel_requested());
    }
    std::fs::remove_dir_all(&data_dir).expect("test data should be removed");
}

#[test]
fn connection_loss_codes_are_recognized_regardless_of_whether_they_were_in_flight() {
    assert!(is_connection_loss("DB_CONNECTION_LOST"));
    assert!(is_connection_loss("DB_CONNECTION_LOST_IN_FLIGHT"));
    assert!(!is_connection_loss("DB_QUERY_SYNTAX_ERROR"));
    assert!(!is_connection_loss(""));
}

#[test]
fn a_lost_connection_skips_the_transaction_probe() {
    use db_pro_core::application::{MultiQueryError, MultiQueryResult};

    for (lost, probed) in [
        (DbError::ConnectionLost("gone".into()), false),
        (DbError::ConnectionLostInFlight("gone".into()), false),
        (DbError::QueryFailed("syntax".into()), true),
    ] {
        let script = MultiQueryResult {
            results: Vec::new(),
            result_kinds: Vec::new(),
            total_duration_ms: 0,
            error: Some((0, MultiQueryError::from(lost))),
        };
        let code = script.error.as_ref().map(|(_, error)| error.code.clone());
        assert_eq!(script_needs_transaction_probe(&Ok(script)), probed, "{code:?}");
    }

    for (error, probed) in [
        (DbError::ConnectionLost("gone".into()), false),
        (DbError::ConnectionLostInFlight("gone".into()), false),
        (DbError::QueryFailed("syntax".into()), true),
    ] {
        let failed: Result<(), DbErrorDto> = Err(error.into());
        assert_eq!(run_needs_transaction_probe(&failed), probed, "{failed:?}");
        let failed_script = failed.map(|()| unreachable!());
        assert_eq!(script_needs_transaction_probe(&failed_script), probed);
    }
}
