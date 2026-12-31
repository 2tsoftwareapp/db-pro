//! Tests for the runtime worker and its command handlers.
use std::time::Duration;

use db_pro_core::domain::agent::{AgentDocumentSnapshot, AgentMode, AgentSession, AgentToolOutput};
use db_pro_core::domain::agent_context::AgentContext as StructuredAgentContext;
use db_pro_core::domain::agent_workflow::{AgentExecutionContext, AgentWorkflow};
use tokio_util::sync::CancellationToken;

use super::{agent_lifecycle::*, connection::await_test_or_cancel, prediction::prediction_backoff, *};
use crate::{
    agent_executor::AgentConnectionTargetGeneration, AgentRunOrchestrator, AgentWorkflowEvent, CodexProviderError,
};

#[tokio::test]
async fn cancelling_connection_test_drops_the_active_future() {
    use std::sync::atomic::{AtomicBool, Ordering};

    struct DropFlag(Arc<AtomicBool>);

    impl Drop for DropFlag {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    let dropped = Arc::new(AtomicBool::new(false));
    let test_dropped = Arc::clone(&dropped);
    let test = async move {
        let _drop_flag = DropFlag(test_dropped);
        std::future::pending::<()>().await;
        Some(())
    };
    let (cancel_tx, cancel_rx) = oneshot::channel();
    let task = tokio::spawn(await_test_or_cancel(test, cancel_rx));
    tokio::task::yield_now().await;
    cancel_tx.send(()).expect("test should still be waiting");

    assert_eq!(task.await.expect("cancellation task should finish"), None);
    assert!(dropped.load(Ordering::SeqCst));
}

#[test]
fn older_agent_task_cleanup_cannot_remove_newer_continuation_cancellation() {
    let cancellations: AgentCancellationMap = Arc::new(Mutex::new(HashMap::new()));
    let run_id = AgentRunId::new();
    let session_id = db_pro_core::domain::agent::AgentSessionId::new();
    let (older_task_id, _) = register_agent_cancellation(
        &cancellations,
        run_id,
        session_id,
        "query-1".to_owned(),
        Some("connection-1".to_owned()),
    );
    let (newer_task_id, _) = register_agent_cancellation(
        &cancellations,
        run_id,
        session_id,
        "query-1".to_owned(),
        Some("connection-1".to_owned()),
    );

    remove_agent_cancellation_if_current(&cancellations, run_id, older_task_id);

    let entries = cancellations.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    assert!(
        entries.get(&run_id).is_some_and(|entry| entry.task_id == newer_task_id),
        "stale task cleanup must not clobber the active continuation cancellation entry"
    );
    drop(entries);

    remove_agent_cancellation_if_current(&cancellations, run_id, newer_task_id);
    assert!(cancellations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_empty());
}

#[test]
fn connection_invalidation_cancels_active_agent_task_token() {
    let agent_runs: AgentRunMap = Arc::new(Mutex::new(HashMap::new()));
    let cancellations: AgentCancellationMap = Arc::new(Mutex::new(HashMap::new()));
    let run_id = AgentRunId::new();
    let token = CancellationToken::new();
    cancellations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(
            run_id,
            AgentCancellation {
                task_id: uuid::Uuid::new_v4(),
                token: token.clone(),
                session_id: db_pro_core::domain::agent::AgentSessionId::new(),
                document_id: "query-1".to_owned(),
                connection_id: Some("conn-a".to_owned()),
            },
        );

    let events = invalidate_agent_runs_for_connection(&agent_runs, &cancellations, "conn-a", None, &HashMap::new());

    assert!(token.is_cancelled());
    assert_eq!(events.len(), 1, "{events:?}");
    assert!(cancellations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_empty());
}

#[tokio::test]
async fn worker_drains_buffered_commands_after_command_sender_closes() {
    let data_dir = std::env::temp_dir().join(format!("db-pro-drain-test-{}", uuid::Uuid::new_v4()));
    let runtime = DbProRuntime::new(&data_dir)
        .await
        .expect("test runtime should initialize");
    let (command_tx, mut event_rx) = spawn_worker(runtime, 8);
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(3), event_rx.recv())
            .await
            .expect("worker should announce readiness"),
        Some(RuntimeEvent::AgentProviderReady { .. })
    ));

    command_tx
        .send(RuntimeCommand::ListConnections {
            request_id: RuntimeRequestId(71),
        })
        .await
        .expect("first command should be buffered");
    command_tx
        .send(RuntimeCommand::ListConnections {
            request_id: RuntimeRequestId(72),
        })
        .await
        .expect("second command should be buffered");
    drop(command_tx);

    let mut completed = Vec::new();
    while completed.len() < 2 {
        match tokio::time::timeout(Duration::from_secs(3), event_rx.recv())
            .await
            .expect("buffered commands should complete before shutdown")
        {
            Some(RuntimeEvent::ConnectionsLoaded { request_id, .. }) => completed.push(request_id),
            Some(_) => {}
            None => panic!("worker exited before draining buffered commands"),
        }
    }
    assert_eq!(completed, vec![RuntimeRequestId(71), RuntimeRequestId(72)]);
    assert!(tokio::time::timeout(Duration::from_secs(3), event_rx.recv())
        .await
        .expect("worker should stop after draining")
        .is_none());
    std::fs::remove_dir_all(&data_dir).expect("temporary runtime data should be removed");
}

#[tokio::test]
async fn cancel_test_connection_command_closes_the_pending_provider_socket() {
    use std::time::Duration;
    use tokio::io::AsyncReadExt;
    use tokio::net::TcpListener;

    let data_dir = std::env::temp_dir().join(format!("db-pro-cancel-test-{}", uuid::Uuid::new_v4()));
    let runtime = DbProRuntime::new(&data_dir)
        .await
        .expect("test runtime should initialize");
    let (command_tx, mut event_rx) = spawn_worker(runtime, 8);
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(3), event_rx.recv())
            .await
            .expect("worker should announce readiness"),
        Some(RuntimeEvent::AgentProviderReady { .. })
    ));

    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("local stalled provider should bind");
    let port = listener.local_addr().expect("listener address").port();
    let request_id = RuntimeRequestId(41);
    let config = db_pro_core::domain::connection::ConnectionConfig {
        name: "cancellation fixture".to_owned(),
        host: "127.0.0.1".to_owned(),
        port,
        database: "fixture".to_owned(),
        username: "fixture".to_owned(),
        driver: db_pro_core::domain::connection::DriverType::Postgres,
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
        create_if_missing: false,
        mongo: None,
    };
    command_tx
        .send(RuntimeCommand::TestConnection {
            request_id,
            connection_id: None,
            config,
            password: "fixture".to_owned(),
        })
        .await
        .expect("test command should reach worker");
    let (mut provider_socket, _) = tokio::time::timeout(Duration::from_secs(3), listener.accept())
        .await
        .expect("test should connect to the stalled provider")
        .expect("provider should accept the test socket");
    let mut startup_message = [0; 1];
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(3), provider_socket.read(&mut startup_message))
            .await
            .expect("PostgreSQL startup message should arrive")
            .expect("startup read should succeed"),
        1
    );

    command_tx
        .send(RuntimeCommand::CancelTestConnection { request_id })
        .await
        .expect("cancel command should reach worker");
    assert!(
        tokio::time::timeout(Duration::from_secs(3), async {
            let mut remaining = [0; 256];
            loop {
                if provider_socket
                    .read(&mut remaining)
                    .await
                    .expect("socket close read should succeed")
                    == 0
                {
                    break;
                }
            }
        })
        .await
        .is_ok(),
        "cancel should close the provider socket"
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(50), event_rx.recv())
            .await
            .is_err(),
        "cancelled request must not emit a completion or failure event"
    );

    drop(command_tx);
    assert!(tokio::time::timeout(Duration::from_secs(3), event_rx.recv())
        .await
        .expect("worker should stop after its command channel closes")
        .is_none());
    std::fs::remove_dir_all(&data_dir).expect("temporary runtime data should be removed");
}
#[test]
fn prediction_backoff_is_bounded_and_only_for_transient_provider_errors() {
    assert_eq!(
        prediction_backoff(&CodexProviderError::Http {
            status: 429,
            body: String::new(),
        }),
        Some(std::time::Duration::from_secs(2))
    );
    assert_eq!(
        prediction_backoff(&CodexProviderError::Http {
            status: 503,
            body: String::new(),
        }),
        Some(std::time::Duration::from_secs(1))
    );
    assert_eq!(prediction_backoff(&CodexProviderError::EmptyResponse), None);
}

#[tokio::test]
async fn disconnect_closes_sqlite_memory_and_reconnect_opens_a_new_database() {
    use std::time::Duration;

    let data_dir = std::env::temp_dir().join(format!("db-pro-disconnect-{}", uuid::Uuid::new_v4()));
    let runtime = DbProRuntime::new(&data_dir)
        .await
        .expect("test runtime should initialize");
    let summary = runtime
        .connection_api()
        .create(
            db_pro_core::domain::connection::ConnectionConfig {
                name: "memory".to_owned(),
                host: String::new(),
                port: 0,
                database: ":memory:".to_owned(),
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
                create_if_missing: false,
                mongo: None,
            },
            "",
        )
        .await
        .expect("sqlite memory connection should be saved");
    let (command_tx, mut event_rx) = spawn_worker(runtime, 8);
    let ready = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
        .await
        .expect("worker should announce readiness");
    assert!(matches!(ready, Some(RuntimeEvent::AgentProviderReady { .. })));

    let connection_id = summary.id;
    let mut request = 1_u64;
    let send_query = |sql: &str, request: &mut u64| {
        *request += 1;
        RuntimeCommand::ExecuteQuery {
            request_id: RuntimeRequestId(*request),
            connection_id: connection_id.clone(),
            sql: sql.to_owned(),
            params: Vec::new(),
            max_rows: None,
            schema: None,
            session_id: None,
            source: db_pro_core::domain::history::QuerySource::Editor,
        }
    };

    command_tx
        .send(RuntimeCommand::Connect {
            request_id: RuntimeRequestId(request),
            connection_id: connection_id.clone(),
        })
        .await
        .expect("connect should reach the worker");
    let connected = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
        .await
        .expect("connect should finish")
        .expect("worker should stay open");
    assert!(matches!(connected, RuntimeEvent::Connected { .. }));

    command_tx
        .send(send_query("CREATE TABLE probe (id INTEGER)", &mut request))
        .await
        .expect("create should reach the worker");
    let created = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
        .await
        .expect("create should finish")
        .expect("worker should stay open");
    assert!(matches!(created, RuntimeEvent::QueryCompleted { .. }), "{created:?}");

    command_tx
        .send(send_query("INSERT INTO probe (id) VALUES (1)", &mut request))
        .await
        .expect("insert should reach the worker");
    let inserted = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
        .await
        .expect("insert should finish")
        .expect("worker should stay open");
    assert!(matches!(inserted, RuntimeEvent::QueryCompleted { .. }), "{inserted:?}");

    command_tx
        .send(RuntimeCommand::Disconnect {
            request_id: RuntimeRequestId(90),
            connection_id: connection_id.clone(),
        })
        .await
        .expect("disconnect should reach the worker");
    let disconnected = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
        .await
        .expect("disconnect should finish")
        .expect("worker should stay open");
    assert!(matches!(
        disconnected,
        RuntimeEvent::OperationCompleted {
            operation: "connection.disconnected",
            ..
        }
    ));

    command_tx
        .send(send_query("SELECT id FROM probe", &mut request))
        .await
        .expect("query after disconnect should reach the worker");
    let closed = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
        .await
        .expect("query after disconnect should finish")
        .expect("worker should stay open");
    match closed {
        RuntimeEvent::QueryFailedDetailed { error, .. } => {
            assert!(error.message.contains("is not active"), "{}", error.message);
        }
        other => panic!("closed handle should reject the query, got {other:?}"),
    }

    command_tx
        .send(RuntimeCommand::Connect {
            request_id: RuntimeRequestId(91),
            connection_id: connection_id.clone(),
        })
        .await
        .expect("reconnect should reach the worker");
    let reconnected = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
        .await
        .expect("reconnect should finish")
        .expect("worker should stay open");
    assert!(matches!(reconnected, RuntimeEvent::Connected { .. }), "{reconnected:?}");

    command_tx
        .send(send_query("SELECT id FROM probe", &mut request))
        .await
        .expect("query after reconnect should reach the worker");
    let fresh = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
        .await
        .expect("query after reconnect should finish")
        .expect("worker should stay open");
    match fresh {
        RuntimeEvent::QueryFailedDetailed { error, .. } => {
            assert!(
                error.message.to_ascii_lowercase().contains("no such table"),
                "{}",
                error.message
            );
        }
        other => panic!("a new memory database has no probe table, got {other:?}"),
    }

    drop(command_tx);
    std::fs::remove_dir_all(&data_dir).expect("temporary runtime data should be removed");
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL fixture configured with DB_PRO_TEST_PG_*"]
async fn disconnect_closes_postgres_session_and_reconnect_opens_a_new_backend_live() {
    use db_pro_core::domain::query::CellValue;
    use std::time::Duration;

    let (Ok(host), Ok(port_raw), Ok(database), Ok(username), Ok(password)) = (
        std::env::var("DB_PRO_TEST_PG_HOST"),
        std::env::var("DB_PRO_TEST_PG_PORT"),
        std::env::var("DB_PRO_TEST_PG_DATABASE"),
        std::env::var("DB_PRO_TEST_PG_USERNAME"),
        std::env::var("DB_PRO_TEST_PG_PASSWORD"),
    ) else {
        eprintln!("skipping PostgreSQL disconnect proof: DB_PRO_TEST_PG_* fixture is not configured");
        return;
    };
    let port: u16 = port_raw.parse().expect("valid DB_PRO_TEST_PG_PORT");

    let data_dir = std::env::temp_dir().join(format!("db-pro-pg-disconnect-{}", uuid::Uuid::new_v4()));
    let runtime = DbProRuntime::new(&data_dir)
        .await
        .expect("test runtime should initialize");
    let summary = runtime
        .connection_api()
        .create(
            db_pro_core::domain::connection::ConnectionConfig {
                name: "pg-idle-live".to_owned(),
                host,
                port,
                database,
                username,
                driver: db_pro_core::domain::connection::DriverType::Postgres,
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
                create_if_missing: false,
                mongo: None,
            },
            &password,
        )
        .await
        .expect("postgres connection should be saved");

    let (command_tx, mut event_rx) = spawn_worker(runtime, 8);
    let ready = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
        .await
        .expect("worker should announce readiness");
    assert!(matches!(ready, Some(RuntimeEvent::AgentProviderReady { .. })));

    let connection_id = summary.id;
    let query_cmd = |request: u64, sql: &str| RuntimeCommand::ExecuteQuery {
        request_id: RuntimeRequestId(request),
        connection_id: connection_id.clone(),
        sql: sql.to_owned(),
        params: Vec::new(),
        max_rows: None,
        schema: None,
        session_id: None,
        source: db_pro_core::domain::history::QuerySource::Editor,
    };

    command_tx
        .send(RuntimeCommand::Connect {
            request_id: RuntimeRequestId(1),
            connection_id: connection_id.clone(),
        })
        .await
        .expect("connect reaches worker");
    let connected = tokio::time::timeout(Duration::from_secs(10), event_rx.recv())
        .await
        .expect("connect finishes")
        .expect("worker open");
    assert!(matches!(connected, RuntimeEvent::Connected { .. }), "{connected:?}");

    command_tx
        .send(query_cmd(2, "SELECT pg_backend_pid()::bigint"))
        .await
        .expect("pid query reaches worker");
    let first_pid = match tokio::time::timeout(Duration::from_secs(10), event_rx.recv())
        .await
        .expect("pid query finishes")
        .expect("worker open")
    {
        RuntimeEvent::QueryCompleted { result, .. } => match result.rows[0].0[0] {
            CellValue::Int64(pid) => pid,
            ref other => panic!("expected Int64 pid, got {other:?}"),
        },
        other => panic!("expected QueryCompleted, got {other:?}"),
    };

    command_tx
        .send(RuntimeCommand::Disconnect {
            request_id: RuntimeRequestId(3),
            connection_id: connection_id.clone(),
        })
        .await
        .expect("disconnect reaches worker");
    let disconnected = tokio::time::timeout(Duration::from_secs(10), event_rx.recv())
        .await
        .expect("disconnect finishes")
        .expect("worker open");
    assert!(matches!(
        disconnected,
        RuntimeEvent::OperationCompleted {
            operation: "connection.disconnected",
            ..
        }
    ));

    // Reconnect must open a fresh backend session; the old backend PID must be gone.
    command_tx
        .send(RuntimeCommand::Connect {
            request_id: RuntimeRequestId(4),
            connection_id: connection_id.clone(),
        })
        .await
        .expect("reconnect reaches worker");
    let reconnected = tokio::time::timeout(Duration::from_secs(10), event_rx.recv())
        .await
        .expect("reconnect finishes")
        .expect("worker open");
    assert!(matches!(reconnected, RuntimeEvent::Connected { .. }), "{reconnected:?}");

    command_tx
        .send(query_cmd(
            5,
            &format!(
                "SELECT pg_backend_pid()::bigint, \
                 (SELECT count(*) FROM pg_stat_activity WHERE pid = {first_pid})::bigint"
            ),
        ))
        .await
        .expect("verification query reaches worker");
    match tokio::time::timeout(Duration::from_secs(10), event_rx.recv())
        .await
        .expect("verification query finishes")
        .expect("worker open")
    {
        RuntimeEvent::QueryCompleted { result, .. } => {
            let new_pid = match result.rows[0].0[0] {
                CellValue::Int64(pid) => pid,
                ref other => panic!("expected Int64 pid, got {other:?}"),
            };
            let old_alive = match result.rows[0].0[1] {
                CellValue::Int64(count) => count,
                ref other => panic!("expected Int64 count, got {other:?}"),
            };
            assert_ne!(new_pid, first_pid, "reconnect must open a new PostgreSQL backend");
            assert_eq!(old_alive, 0, "disconnected PostgreSQL backend must have exited");
        }
        other => panic!("expected QueryCompleted, got {other:?}"),
    }

    drop(command_tx);
    let _ = std::fs::remove_dir_all(&data_dir);
}

#[tokio::test]
async fn execute_query_returns_a_row_from_a_sqlite_file() {
    use std::time::Duration;

    let data_dir = std::env::temp_dir().join(format!("db-pro-file-query-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("query fixture dir");
    let database = data_dir.join("shop.sqlite");
    let runtime = DbProRuntime::new(&data_dir)
        .await
        .expect("test runtime should initialize");
    let summary = runtime
        .connection_api()
        .create(
            db_pro_core::domain::connection::ConnectionConfig {
                name: "shop".to_owned(),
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
                create_if_missing: true, // the test owns a fresh scratch file (#597)
                mongo: None,
            },
            "",
        )
        .await
        .expect("sqlite file connection should be saved");
    let (command_tx, mut event_rx) = spawn_worker(runtime, 8);
    let _ = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
        .await
        .expect("worker should announce readiness");
    let connection_id = summary.id;
    command_tx
        .send(RuntimeCommand::Connect {
            request_id: RuntimeRequestId(1),
            connection_id: connection_id.clone(),
        })
        .await
        .expect("connect should reach the worker");
    let connected = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
        .await
        .expect("connect should finish")
        .expect("worker should stay open");
    assert!(matches!(connected, RuntimeEvent::Connected { .. }), "{connected:?}");

    for (request_id, sql) in [
        (2_u64, "CREATE TABLE products (name TEXT)"),
        (3, "INSERT INTO products (name) VALUES ('keyboard')"),
    ] {
        command_tx
            .send(RuntimeCommand::ExecuteQuery {
                request_id: RuntimeRequestId(request_id),
                connection_id: connection_id.clone(),
                sql: sql.to_owned(),
                params: Vec::new(),
                max_rows: None,
                schema: None,
                session_id: None,
                source: db_pro_core::domain::history::QuerySource::Editor,
            })
            .await
            .expect("statement should reach the worker");
        let event = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
            .await
            .expect("statement should finish")
            .expect("worker should stay open");
        assert!(matches!(event, RuntimeEvent::QueryCompleted { .. }), "{sql}: {event:?}");
    }

    command_tx
        .send(RuntimeCommand::ExecuteQuery {
            request_id: RuntimeRequestId(4),
            connection_id: connection_id.clone(),
            sql: "SELECT name FROM products WHERE name='keyboard'".to_owned(),
            params: Vec::new(),
            max_rows: None,
            schema: None,
            session_id: None,
            source: db_pro_core::domain::history::QuerySource::Editor,
        })
        .await
        .expect("select should reach the worker");
    let selected = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
        .await
        .expect("select should finish")
        .expect("worker should stay open");
    match selected {
        RuntimeEvent::QueryCompleted { result, .. } => {
            assert_eq!(result.row_count, 1, "{result:?}");
            assert!(
                matches!(result.rows[0].0.first(), Some(db_pro_core::domain::query::CellValue::Text(value)) if value == "keyboard"),
                "{result:?}"
            );
        }
        other => panic!("read-only query did not complete: {other:?}"),
    }
    use db_pro_core::domain::monitoring::{AdvisorTarget, StatStatementSort};
    command_tx
        .send(RuntimeCommand::MonitoringSnapshot {
            request_id: RuntimeRequestId(5),
            connection_id: connection_id.clone(),
            sort: StatStatementSort::Advisor(AdvisorTarget::LatestSqliteSelect),
        })
        .await
        .unwrap();
    let event = tokio::time::timeout(Duration::from_secs(5), event_rx.recv())
        .await
        .unwrap()
        .unwrap();
    let RuntimeEvent::MonitoringSnapshotLoaded {
        request_id,
        connection_id: response_id,
        snapshot,
    } = event
    else {
        panic!("advisor failed: {event:?}");
    };
    assert_eq!(request_id, RuntimeRequestId(5));
    assert_eq!(response_id, connection_id);
    let report = snapshot.local.unwrap().advisor.unwrap();
    assert_eq!(report.recommendations.len(), 1, "{report:?}");
    assert!(!report.fingerprint.contains("keyboard"));
    drop(command_tx);
    std::fs::remove_dir_all(&data_dir).expect("temporary runtime data should be removed");
}

struct InvalidationTestProvider;

#[async_trait::async_trait]
impl crate::agent::AgentProvider for InvalidationTestProvider {
    async fn complete(
        &self,
        _request: crate::agent::AgentProviderRequest,
    ) -> Result<Vec<crate::agent::AgentProviderEvent>, CodexProviderError> {
        Ok(vec![crate::agent::AgentProviderEvent::Completed])
    }
}

struct InvalidationTestToolRunner;

#[async_trait::async_trait]
impl crate::AgentToolRunner for InvalidationTestToolRunner {
    async fn execute(
        &self,
        request: &db_pro_core::domain::agent::AgentToolRequest,
        _context: &AgentExecutionContext,
    ) -> Result<db_pro_core::domain::agent::AgentToolResult, db_pro_core::domain::agent_workflow::AgentToolError> {
        Ok(db_pro_core::domain::agent::AgentToolResult {
            tool: request.tool,
            output: AgentToolOutput::Explain {
                plan: "test".to_owned(),
            },
        })
    }
}

fn invalidation_test_orchestrator(connection_id: &str) -> AgentRunOrchestrator {
    let session = AgentSession::new("doc-a", Some(connection_id.to_owned()), None);
    let document = AgentDocumentSnapshot {
        document_id: "doc-a".to_owned(),
        document_version: 1,
        sql: "SELECT 1".to_owned(),
        cursor_offset: 8,
        selection: None,
        current_statement: Some("SELECT 1".to_owned()),
    };
    AgentRunOrchestrator::new(
        Box::new(InvalidationTestProvider),
        Box::new(InvalidationTestToolRunner),
        AgentWorkflow::new(session.clone(), AgentMode::Agent, false),
        AgentExecutionContext::new(session, document, AgentMode::Agent),
        "test".to_owned(),
        StructuredAgentContext {
            document_id: "doc-a".to_owned(),
            document_version: 1,
            connection_id: Some(connection_id.to_owned()),
            schema: None,
            current_sql: "SELECT 1".to_owned(),
            user_request: "test".to_owned(),
            selected_range: None,
            referenced_tables: Vec::new(),
            foreign_keys: Vec::new(),
            diagnostics: Vec::new(),
            result_summary: None,
        },
    )
    .expect("invalidation test orchestrator should start")
}

struct PendingPatchProvider {
    responses: Mutex<std::collections::VecDeque<Vec<crate::agent::AgentProviderEvent>>>,
}

#[async_trait::async_trait]
impl crate::agent::AgentProvider for PendingPatchProvider {
    async fn complete(
        &self,
        _request: crate::agent::AgentProviderRequest,
    ) -> Result<Vec<crate::agent::AgentProviderEvent>, CodexProviderError> {
        self.responses
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .pop_front()
            .ok_or(CodexProviderError::EmptyResponse)
    }
}

fn pending_patch_orchestrator() -> AgentRunOrchestrator {
    let session = AgentSession::new("doc-a", None, None);
    let document = AgentDocumentSnapshot {
        document_id: "doc-a".to_owned(),
        document_version: 1,
        sql: "SELECT 1".to_owned(),
        cursor_offset: 8,
        selection: None,
        current_statement: Some("SELECT 1".to_owned()),
    };
    let patch_call = crate::agent::AgentProviderEvent::ToolCall(db_pro_core::domain::agent::AgentToolCall {
        call_id: "patch-1".to_owned(),
        tool: db_pro_core::domain::agent::AgentTool::PatchQuery,
        input: db_pro_core::domain::agent::AgentToolInput::Patch {
            patch: db_pro_core::domain::agent::AgentSqlPatch {
                document_id: "doc-a".to_owned(),
                expected_version: 1,
                range: (0, 8),
                replacement: "SELECT 2".to_owned(),
            },
        },
    });
    AgentRunOrchestrator::new(
        Box::new(PendingPatchProvider {
            responses: Mutex::new(
                vec![vec![patch_call], vec![crate::agent::AgentProviderEvent::Completed]]
                    .into_iter()
                    .collect(),
            ),
        }),
        Box::new(InvalidationTestToolRunner),
        AgentWorkflow::new(session.clone(), AgentMode::Edit, false),
        AgentExecutionContext::new(session, document, AgentMode::Edit),
        "update the query".to_owned(),
        StructuredAgentContext {
            document_id: "doc-a".to_owned(),
            document_version: 1,
            connection_id: None,
            schema: None,
            current_sql: "SELECT 1".to_owned(),
            user_request: "update the query".to_owned(),
            selected_range: None,
            referenced_tables: Vec::new(),
            foreign_keys: Vec::new(),
            diagnostics: Vec::new(),
            result_summary: None,
        },
    )
    .expect("pending patch orchestrator should start")
}

#[tokio::test]
async fn confirmation_is_resumable_as_soon_as_its_event_is_published() {
    let data_dir = std::env::temp_dir().join(format!("db-pro-agent-parking-{}", uuid::Uuid::new_v4()));
    let runtime = DbProRuntime::new(&data_dir)
        .await
        .expect("test runtime should initialize");
    let (command_tx, mut event_rx) = spawn_worker(runtime, 8);
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(3), event_rx.recv())
            .await
            .expect("worker should announce readiness"),
        Some(RuntimeEvent::AgentProviderReady { .. })
    ));

    let mut orchestrator = pending_patch_orchestrator();
    let events = orchestrator.run().await;
    let request_hash = events
        .iter()
        .find_map(|event| match event {
            AgentWorkflowEvent::ConfirmationRequired { request_hash, .. } => Some(request_hash.clone()),
            _ => None,
        })
        .expect("fixture should publish a patch confirmation");
    assert!(orchestrator.has_pending_confirmation());
    let run_id = orchestrator.run_id().expect("run id");
    let session_id = orchestrator.workflow().session().id;
    let document_id = orchestrator.workflow().session().document_id.clone();
    let request_id = RuntimeRequestId(91);
    command_tx
        .send(RuntimeCommand::ParkCompletedAgentRun {
            completed: Box::new(CompletedAgentRun {
                orchestrator,
                run_id,
                session_id,
                document_id: document_id.clone(),
                connection_id: None,
                target_generation: AgentConnectionTargetGeneration::default(),
                request_id,
            }),
            events,
        })
        .await
        .expect("completion handoff should reach the worker");

    let mut confirmation_published = false;
    while !confirmation_published {
        match tokio::time::timeout(Duration::from_secs(3), event_rx.recv())
            .await
            .expect("confirmation should be published")
            .expect("worker should stay open")
        {
            RuntimeEvent::AgentWorkflow {
                event: AgentWorkflowEvent::ConfirmationRequired { .. },
                ..
            } => confirmation_published = true,
            RuntimeEvent::AgentFailed { message, .. } => {
                panic!("unexpected agent failure before publication: {message}")
            }
            _ => {}
        }
    }

    let continue_request = RuntimeRequestId(92);
    command_tx
        .send(RuntimeCommand::ContinueAgentWorkflow {
            request_id: continue_request,
            run_id,
            approved: false,
            current_document: None,
            applied_patch: None,
            confirmation_request_hash: request_hash,
        })
        .await
        .expect("immediate continuation should reach the worker");

    let mut continuation_completed = false;
    while !continuation_completed {
        match tokio::time::timeout(Duration::from_secs(3), event_rx.recv())
            .await
            .expect("continuation should finish")
            .expect("worker should stay open")
        {
            RuntimeEvent::AgentFailed { message, .. } => panic!("immediate continuation failed: {message}"),
            RuntimeEvent::AgentWorkflow {
                event: AgentWorkflowEvent::Completed { .. },
                ..
            } => continuation_completed = true,
            _ => {}
        }
    }
    drop(command_tx);
    std::fs::remove_dir_all(&data_dir).expect("temporary runtime data should be removed");
}

#[tokio::test]
async fn connection_invalidation_removes_pending_runs_and_returns_terminal_events() {
    let agent_runs: AgentRunMap = Arc::new(Mutex::new(HashMap::new()));
    let matching = invalidation_test_orchestrator("conn-a");
    let matching_run_id = matching.run_id().expect("matching run id");
    let other = invalidation_test_orchestrator("conn-b");
    let other_run_id = other.run_id().expect("other run id");
    agent_runs
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(matching_run_id, matching);
    agent_runs
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(other_run_id, other);

    let cancellations: AgentCancellationMap = Arc::new(Mutex::new(HashMap::new()));
    let generations: AgentTargetGenerationMap = Arc::new(Mutex::new(HashMap::new()));
    let matching_generation = AgentConnectionTargetGeneration::default();
    let other_generation = AgentConnectionTargetGeneration::default();
    generations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .extend([
            (
                matching_run_id,
                AgentTargetGenerationEntry {
                    connection_id: Some("conn-a".to_owned()),
                    generation: matching_generation.clone(),
                },
            ),
            (
                other_run_id,
                AgentTargetGenerationEntry {
                    connection_id: Some("conn-b".to_owned()),
                    generation: other_generation.clone(),
                },
            ),
        ]);
    let mutation_states = revoke_agent_target_generations_for_connection(&generations, "conn-a");
    let events = invalidate_agent_runs_for_connection(&agent_runs, &cancellations, "conn-a", None, &mutation_states);

    assert_eq!(events.len(), 1, "{events:?}");
    assert!(matches!(
        events.first(),
        Some(AgentWorkflowEvent::Failed { run_id, message, .. })
            if *run_id == matching_run_id && message.contains("target connection changed")
    ));
    let runs = agent_runs.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    assert!(!runs.contains_key(&matching_run_id));
    assert!(runs.contains_key(&other_run_id));
    let generations = generations.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    assert!(!generations.contains_key(&matching_run_id));
    assert!(generations.contains_key(&other_run_id));
    drop(generations);
    assert!(
        !matching_generation.is_current_for_execution(None),
        "invalidation must revoke the shared generation object, not only remove its map entry"
    );
    assert!(other_generation.is_current_for_execution(None));
}

#[test]
fn stop_signals_connection_backend_before_cancelling_agent_task() {
    let source = include_str!("../agent.rs");
    let handler = source
        .split_once("async fn cancel_agent_workflow(")
        .expect("cancel command handler")
        .1
        .split_once("async fn stop_active_agent_run(")
        .expect("active run cancellation")
        .0;
    assert!(handler.contains("self.stop_active_agent_run(run_id, cancellation, mutation_state).await"));
    assert!(!handler.contains("cancellation.token.cancel()"));
    let start = source
        .find("async fn stop_active_agent_run(")
        .expect("active run cancellation");
    let end = source[start..]
        .find("async fn forget_agent(")
        .map(|offset| start + offset)
        .expect("next command handler");
    let body = &source[start..end];
    let backend_cancel = body
        .find("cancel_agent_connection_backend(&self.runtime, &connection_id).await")
        .expect("backend cancellation is awaited in the worker");
    let token_cancel = body
        .find("cancellation.token.cancel()")
        .expect("agent task token cancellation");
    assert!(
        backend_cancel < token_cancel,
        "the backend pid must still be published when the cancel signal is sent"
    );
    assert!(
        !body[..token_cancel].contains("tokio::spawn"),
        "backend cancellation must not be fire-and-forget before dropping the query future"
    );
}

#[test]
fn mutation_in_flight_stop_message_is_unknown_but_settled_mutation_is_not() {
    let in_flight = AgentMutationState {
        dispatched: true,
        in_flight: true,
    };
    let settled = AgentMutationState {
        dispatched: true,
        in_flight: false,
    };
    let none = AgentMutationState::default();

    assert!(in_flight
        .stop_message()
        .is_some_and(|message| message.contains("outcome is unknown")));
    let settled_message = settled
        .stop_message()
        .expect("settled mutation must not become a clean Cancelled");
    assert!(settled_message.contains("inspect the target database state"));
    assert!(!settled_message.contains("outcome is unknown"));
    assert!(none.stop_message().is_none());
}

#[test]
fn worker_stop_terminal_event_is_failed_after_mutation_and_cancelled_without_one() {
    let run_id = AgentRunId::new();
    let session_id = db_pro_core::domain::agent::AgentSessionId::new();
    let clean = || AgentWorkflowEvent::Cancelled {
        run_id,
        session_id,
        document_id: "query-1".to_owned(),
    };

    let in_flight = agent_stop_terminal_event(
        run_id,
        session_id,
        "query-1".to_owned(),
        AgentMutationState {
            dispatched: true,
            in_flight: true,
        },
        clean(),
    );
    assert!(
        matches!(in_flight, AgentWorkflowEvent::Failed { ref message, .. } if message.contains("outcome is unknown")),
        "in-flight mutation must never become a clean Cancelled: {in_flight:?}"
    );

    let settled = agent_stop_terminal_event(
        run_id,
        session_id,
        "query-1".to_owned(),
        AgentMutationState {
            dispatched: true,
            in_flight: false,
        },
        clean(),
    );
    assert!(
        matches!(settled, AgentWorkflowEvent::Failed { ref message, .. } if message.contains("inspect the target database state")),
        "settled mutation must remain non-clean but need not claim unknown outcome: {settled:?}"
    );

    let no_mutation = agent_stop_terminal_event(
        run_id,
        session_id,
        "query-1".to_owned(),
        AgentMutationState::default(),
        clean(),
    );
    assert!(matches!(no_mutation, AgentWorkflowEvent::Cancelled { .. }));
}

#[test]
fn connection_invalidation_marks_in_flight_mutation_outcome_unknown() {
    let agent_runs: AgentRunMap = Arc::new(Mutex::new(HashMap::new()));
    let cancellations: AgentCancellationMap = Arc::new(Mutex::new(HashMap::new()));
    let run_id = AgentRunId::new();
    cancellations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(
            run_id,
            AgentCancellation {
                task_id: uuid::Uuid::new_v4(),
                token: CancellationToken::new(),
                session_id: db_pro_core::domain::agent::AgentSessionId::new(),
                document_id: "query-1".to_owned(),
                connection_id: Some("conn-a".to_owned()),
            },
        );
    let mutation_states = HashMap::from([(
        run_id,
        AgentMutationState {
            dispatched: true,
            in_flight: true,
        },
    )]);

    let events = invalidate_agent_runs_for_connection(&agent_runs, &cancellations, "conn-a", None, &mutation_states);

    assert!(matches!(
        events.first(),
        Some(AgentWorkflowEvent::Failed { message, .. })
            if message.contains("outcome is unknown") && message.contains("mutation may have committed")
    ));
}

#[test]
fn connection_invalidation_reports_backend_cancel_failure_as_unknown_outcome() {
    let agent_runs: AgentRunMap = Arc::new(Mutex::new(HashMap::new()));
    let cancellations: AgentCancellationMap = Arc::new(Mutex::new(HashMap::new()));
    let run_id = AgentRunId::new();
    cancellations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(
            run_id,
            AgentCancellation {
                task_id: uuid::Uuid::new_v4(),
                token: CancellationToken::new(),
                session_id: db_pro_core::domain::agent::AgentSessionId::new(),
                document_id: "query-1".to_owned(),
                connection_id: Some("conn-a".to_owned()),
            },
        );

    let events = invalidate_agent_runs_for_connection(
        &agent_runs,
        &cancellations,
        "conn-a",
        Some("permission denied"),
        &HashMap::new(),
    );

    assert!(matches!(
        events.first(),
        Some(AgentWorkflowEvent::Failed { message, .. })
            if message.contains("outcome is unknown") && message.contains("permission denied")
    ));
}

#[test]
fn connection_invalidation_signals_backend_before_removing_agent_tasks() {
    let source = include_str!("../connection.rs")
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect::<String>();
    let mut offset = 0;
    for command in ["fnupdate_connection(", "fndelete_connection(", "fndisconnect("] {
        let start = source[offset..]
            .find(command)
            .map(|index| offset + index)
            .unwrap_or_else(|| panic!("{command} handler"));
        let revoke = source[start..]
            .find("revoke_agent_target_generations_for_connection(")
            .map(|index| start + index)
            .unwrap_or_else(|| panic!("{command} revokes agent generations"));
        let backend_cancel = source[start..]
            .find("cancel_agent_connection_backend(&self.runtime,&connection_id).await")
            .map(|index| start + index)
            .unwrap_or_else(|| panic!("{command} awaits backend cancellation"));
        let invalidate = source[start..]
            .find("invalidate_agent_runs_for_connection(")
            .map(|index| start + index)
            .unwrap_or_else(|| panic!("{command} invalidates agent runs"));
        assert!(
            revoke < backend_cancel && backend_cancel < invalidate,
            "{command} must revoke before backend cancellation and drop in-flight futures last"
        );
        offset = invalidate;
    }
}

mod change_journal {
    use super::*;
    use db_pro_core::application::table_data_service::TableDataMutation;
    use db_pro_core::domain::{
        change_journal::{AuditFormat, ChangeCommand as Cmd, ChangeEvent, ChangeJournalEntry},
        connection::{ConnectionConfig, ConnectionEnvironment, ConnectionId, DriverType},
        query::{CellValue, QueryParam},
    };
    use db_pro_core::ports::{DbConnector, DocumentAction, DocumentResponse};

    async fn fixture(prod: bool) -> (Arc<DbProRuntime>, ConnectionId) {
        let dir = std::env::temp_dir().join(format!("dbpro-changes-{}", uuid::Uuid::new_v4()));
        let runtime = DbProRuntime::new(&dir).await.unwrap();
        let config = ConnectionConfig {
            name: "journal".into(),
            driver: DriverType::SQLite,
            database: dir.join("test.sqlite").display().to_string(),
            create_if_missing: true,
            tags: vec!["guard:max-rows=1".into(), "journal:exclude=sensitive".into()],
            ..Default::default()
        };
        let conn = runtime.connections().create(config.clone(), "").await.unwrap();
        let handle = runtime.connections().connect(&conn.id).await.unwrap();
        for sql in [
            "CREATE TABLE items(id INTEGER PRIMARY KEY,a TEXT,b INTEGER,c BLOB,other TEXT)",
            "INSERT INTO items VALUES(1,'old',2,X'0080',NULL),(2,'other',4,NULL,NULL)",
            "CREATE TABLE sensitive(id INTEGER PRIMARY KEY)",
        ] {
            runtime.connector().execute(&handle, sql, &[]).await.unwrap();
        }
        if prod {
            runtime.connections().disconnect(&conn.id).await.unwrap();
            runtime
                .connections()
                .update(
                    &conn.id,
                    ConnectionConfig {
                        environment: ConnectionEnvironment::Production,
                        ..config
                    },
                    None,
                )
                .await
                .unwrap();
            runtime.connections().connect(&conn.id).await.unwrap();
        }
        (runtime, conn.id)
    }

    async fn send(rt: &DbProRuntime, id: ConnectionId, cmd: Cmd) -> Result<ChangeEvent, String> {
        let response = document_request(rt, id, DocumentAction::Changes(cmd))
            .await
            .map_err(|e| e.to_string())?;
        let DocumentResponse::Documents(records) = response else {
            panic!()
        };
        Ok(serde_json::from_str(&records[0].extended_json).unwrap())
    }

    async fn entries(rt: &DbProRuntime, id: ConnectionId) -> Vec<ChangeJournalEntry> {
        let ChangeEvent::Entries(entries) = send(rt, id, Cmd::List).await.unwrap() else {
            panic!()
        };
        entries
    }

    async fn edit(rt: &DbProRuntime, id: ConnectionId) -> ChangeJournalEntry {
        let mutation = TableDataMutation::Update {
            columns: vec!["a".into(), "b".into(), "c".into()],
            data_types: vec!["TEXT".into(), "INTEGER".into(), "BLOB".into()],
            values: vec![CellValue::Text("new".into()), CellValue::Int64(5), CellValue::Null],
            original_values: vec![
                CellValue::Text("old".into()),
                CellValue::Int64(2),
                CellValue::Bytes(vec![0, 128]),
            ],
            pk_columns: vec!["id".into()],
            pk_values: vec![CellValue::Int64(1)],
        };
        assert_eq!(
            rt.table_data()
                .apply_mutations(&id, "main", "items", &[mutation])
                .await
                .unwrap(),
            1
        );
        let entry = entries(rt, id).await.remove(0);
        assert_eq!(
            entry.before_image_json.as_ref().unwrap()["a"],
            QueryParam::Text("old".into())
        );
        assert_eq!(entry.after_image_json.as_ref().unwrap()["b"], QueryParam::Int64(5));
        entry
    }

    #[tokio::test]
    async fn grid_undo_and_exports() {
        let (rt, id) = fixture(false).await;
        let handle = rt.registry().get(&id).unwrap();
        let read = || async {
            rt.connector()
                .query(&handle, "SELECT * FROM items ORDER BY id", &[])
                .await
                .unwrap()
                .rows
                .into_iter()
                .map(|row| row.0)
                .collect::<Vec<_>>()
        };
        let original = read().await;
        let entry = edit(&rt, id).await;
        assert_ne!(original, read().await);
        assert!(matches!(
            send(&rt, id, Cmd::PreviewUndo(entry.id)).await.unwrap(),
            ChangeEvent::UndoPlan { .. }
        ));
        send(&rt, id, Cmd::Undo(entry.id)).await.unwrap();
        assert_eq!(original, read().await);
        assert!(entries(&rt, id).await[0].undone_at.is_some());
        assert!(send(&rt, id, Cmd::Undo(entry.id)).await.is_err());
        rt.connector()
            .execute(&handle, "INSERT INTO sensitive DEFAULT VALUES", &[])
            .await
            .unwrap();
        for format in [AuditFormat::Csv, AuditFormat::Json] {
            let ChangeEvent::Exported(data) = send(&rt, id, Cmd::Export(format)).await.unwrap() else {
                panic!()
            };
            assert!(data.contains(&entry.id.to_string()));
            assert!(!data.contains("sensitive"));
        }
        for sql in [
            "DELETE FROM items WHERE id=1",
            "INSERT INTO items(a) VALUES('generated')",
        ] {
            rt.connector().execute(&handle, sql, &[]).await.unwrap();
            let entry = entries(&rt, id).await.remove(0);
            send(&rt, id, Cmd::Undo(entry.id)).await.unwrap();
            assert_eq!(original, read().await);
        }
    }

    #[tokio::test]
    async fn failed_grid_commit_leaves_no_entries_and_reinsert_conflicts() {
        let (rt, id) = fixture(false).await;
        let original = entries(&rt, id).await;
        let delete = |key| TableDataMutation::Delete {
            pk_columns: vec!["id".into()],
            pk_values: vec![CellValue::Int64(key)],
        };
        assert!(rt
            .table_data()
            .apply_mutations(&id, "main", "items", &[delete(1), delete(99)])
            .await
            .is_err());
        assert_eq!(entries(&rt, id).await, original);
        rt.table_data()
            .apply_mutations(&id, "main", "items", &[delete(1)])
            .await
            .unwrap();
        let entry = entries(&rt, id).await.remove(0);
        let h = rt.registry().get(&id).unwrap();
        rt.connector()
            .execute(&h, "INSERT INTO items(id,a) VALUES(1,'replacement')", &[])
            .await
            .unwrap();
        assert!(send(&rt, id, Cmd::Undo(entry.id))
            .await
            .unwrap_err()
            .contains("Undo conflict"));
    }

    #[tokio::test]
    async fn external_change_conflicts() {
        let (rt, id) = fixture(false).await;
        let entry = edit(&rt, id).await;
        let config = rt.connections().get(&id).await.unwrap().unwrap().config;
        let external = rt.connector().connect(&config, "").await.unwrap();
        rt.connector()
            .execute(&external, "UPDATE items SET other='external' WHERE id=1", &[])
            .await
            .unwrap();
        let err = send(&rt, id, Cmd::Undo(entry.id)).await.unwrap_err();
        assert!(err.contains("Undo conflict"), "{err}");
        assert!(entries(&rt, id).await[0].undone_at.is_none());
        assert_eq!(
            rt.connector()
                .query(&external, "SELECT other FROM items WHERE id=1", &[])
                .await
                .unwrap()
                .rows[0]
                .0[0],
            CellValue::Text("external".into())
        );
    }

    #[tokio::test]
    async fn production_delete_preview_rolls_back_until_confirmed() {
        let (rt, id) = fixture(true).await;
        let h = rt.registry().get(&id).unwrap();
        let connector = rt.connector();
        assert!(connector
            .execute(&h, "DELETE FROM items WHERE id=1", &[])
            .await
            .is_err());
        send(&rt, id, Cmd::Unlock).await.unwrap();
        let sql = "DELETE FROM items";
        assert!(connector.execute(&h, sql, &[]).await.is_err());
        assert!(connector
            .execute(&h, "DELETE FROM items WHERE id > 0", &[])
            .await
            .is_err());
        let ChangeEvent::WritePreview {
            preview,
            rows,
            require_name,
            ..
        } = send(&rt, id, Cmd::PreviewWrite(sql.into())).await.unwrap()
        else {
            panic!()
        };
        assert!(require_name);
        assert_eq!(rows, 2);
        assert_eq!(
            connector.query(&h, "SELECT * FROM items", &[]).await.unwrap().row_count,
            2
        );
        send(
            &rt,
            id,
            Cmd::ConfirmWrite {
                preview,
                table: "items".into(),
            },
        )
        .await
        .unwrap();
        assert_eq!(
            connector.query(&h, "SELECT * FROM items", &[]).await.unwrap().row_count,
            0
        );
        send(&rt, id, Cmd::Lock).await.unwrap();
        assert!(connector
            .execute(&h, "INSERT INTO items DEFAULT VALUES", &[])
            .await
            .is_err());
    }
}
