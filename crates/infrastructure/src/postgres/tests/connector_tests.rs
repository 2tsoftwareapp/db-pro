//! Tests for `../connector.rs` (moved out of the source file).
use super::{with_query_timeout, PostgresConnector, PostgresDialect};
use db_pro_core::application::sql_builder::{build_select, SortClause, SortDir};
use db_pro_core::domain::connection::{ConnectionConfig, ConnectionHandle, DriverType, SslMode};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::query::QueryParam;
use db_pro_core::ports::SqlDialect;
use db_pro_core::ports::{DbConnector, ExecutionRevocation};
use std::time::Duration;

#[test]
fn table_pagination_uses_postgres_placeholders() {
    let (sql, params) = build_select(
        &PostgresDialect,
        "public",
        "customers",
        &[],
        &[SortClause {
            column: "id".to_owned(),
            direction: SortDir::Asc,
        }],
        100,
        200,
    )
    .expect("PostgreSQL pagination should build");

    assert_eq!(
        sql,
        r#"SELECT * FROM "public"."customers" ORDER BY "id" ASC LIMIT $1 OFFSET $2"#
    );
    assert_eq!(params.len(), 2);
}

#[tokio::test]
async fn postgres_operation_timeout_returns_query_timeout() {
    let error = with_query_timeout(Duration::from_millis(1), async {
        tokio::time::sleep(Duration::from_millis(25)).await;
        Ok::<_, DbError>(())
    })
    .await
    .expect_err("operation should exceed its configured deadline");

    assert!(matches!(error, DbError::QueryTimeout { timeout_ms: 1 }));
}

/// Owned schema `execute_batch` has no live server in unit tests. This checks the
/// shipped function publishes `pg_backend_pid` and holds that guard across the statements.
fn owned_execute_batch_publishes_backend_before_statements() {
    let source = include_str!("../connector.rs");
    let start = source.find("async fn execute_batch(").expect("owned execute_batch");
    let rest = &source[start..];
    let end = rest
        .find("\n    async fn execute_transaction(")
        .expect("execute_transaction follows");
    let body = &rest[..end];
    let hold = body.find("let _batch_backend").expect("guard is held for the batch");
    let pid = body
        .find("SELECT pg_backend_pid()")
        .expect("pid is read on the batch connection");
    let track = body.find("self.track_backend(").expect("pid is published for Stop");
    let statements = body
        .find("for statement in statements")
        .expect("statements follow the publish");
    assert!(hold < pid && pid < track && track < statements);
}

#[tokio::test]
async fn recorded_batch_backend_is_what_cancel_targets() {
    owned_execute_batch_publishes_backend_before_statements();
    let connector = PostgresConnector::new();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy("postgres://127.0.0.1:1/none")
        .expect("lazy pool does not connect");
    let handle_id = 7;
    connector.pools.write().await.insert(
        handle_id,
        super::PoolEntry {
            changes: Default::default(),
            pool,
            query_timeout: Duration::from_secs(1),
            max_rows: 10,
            readonly: false,
            active_backends: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            open_session: crate::transaction_session::SessionSlot::default(),
        },
    );
    let handle = ConnectionHandle::new(handle_id);
    connector
        .cancel(&handle)
        .await
        .expect("an idle batch has nothing to cancel");

    let guard = connector.track_backend(handle_id, 4242, false).await;
    assert!(guard.is_some(), "the batch must publish its backend");
    let error = connector
        .cancel(&handle)
        .await
        .expect_err("Stop must send pg_cancel_backend for the published pid");
    assert!(
        matches!(
            error,
            DbError::QueryFailed(_)
                | DbError::ConnectionFailed(_)
                | DbError::ConnectionTimeout(_)
                | DbError::Io(_)
                | DbError::QueryTimeout { .. }
        ),
        "cancel reached the server call instead of treating the batch as idle: {error:?}"
    );
    drop(guard);
    connector
        .cancel(&handle)
        .await
        .expect("the backend is dropped when the batch ends");
}

#[tokio::test]
async fn execute_batch_that_never_starts_does_not_leave_a_backend_published() {
    let connector = PostgresConnector::new();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy("postgres://127.0.0.1:1/none")
        .expect("lazy pool does not connect");
    let handle_id = 8;
    connector.pools.write().await.insert(
        handle_id,
        super::PoolEntry {
            changes: Default::default(),
            pool,
            query_timeout: Duration::from_millis(200),
            max_rows: 10,
            readonly: false,
            active_backends: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            open_session: crate::transaction_session::SessionSlot::default(),
        },
    );
    let handle = ConnectionHandle::new(handle_id);
    let error = connector
        .execute_batch(&handle, &["CREATE TABLE batch_pid (id int)".to_owned()])
        .await
        .expect_err("begin cannot reach a server");
    assert!(
        matches!(
            error,
            DbError::QueryFailed(_)
                | DbError::ConnectionFailed(_)
                | DbError::ConnectionTimeout(_)
                | DbError::Io(_)
                | DbError::QueryTimeout { .. }
        ),
        "begin failed before a backend could be published: {error:?}"
    );
    connector
        .cancel(&handle)
        .await
        .expect("a batch that never started must not leave a backend for Stop");
}

#[test]
fn owned_execute_parameterized_transaction_publishes_backend_and_sets_search_path() {
    let source = include_str!("../connector.rs");
    let start = source
        .find("async fn execute_parameterized_transaction(")
        .expect("owned execute_parameterized_transaction");
    let rest = &source[start..];
    let end = rest.find("\n    async fn introspect(").expect("introspect follows");
    let body = &rest[..end];
    let hold = body
        .find("let _active_backend")
        .expect("guard is held for the parameterized transaction");
    let pid = body
        .find("SELECT pg_backend_pid()")
        .expect("pid is read on the parameterized transaction connection");
    let track = body.find("self.track_backend(").expect("pid is published for Stop");
    let search_path = body
        .find("super::search_path::set_local_search_path(")
        .expect("search path is set for the parameterized transaction");
    let statements = body
        .find("for (index, statement) in statements.iter().enumerate()")
        .expect("statements follow search path setup");
    assert!(hold < pid && pid < track && track < search_path && search_path < statements);
}

#[tokio::test]
async fn postgres_cancel_without_active_pool_returns_connection_failed() {
    let connector = PostgresConnector::new();
    let error = connector
        .cancel(&ConnectionHandle::new(1))
        .await
        .expect_err("cancel on unknown handle should fail");

    assert!(matches!(error, DbError::ConnectionFailed(_)));
}

#[test]
fn revocable_cancel_filters_out_ordinary_editor_backends() {
    let ordinary = super::ActiveBackendPid {
        operation_id: 1,
        pid: 101,
        terminate_on_cancel: false,
    };
    let revocable = super::ActiveBackendPid {
        operation_id: 2,
        pid: 202,
        terminate_on_cancel: true,
    };
    let editor_scoped: Vec<i32> = super::cancel_backend_candidates(vec![ordinary, revocable], false)
        .into_iter()
        .map(|backend| backend.pid)
        .collect();
    assert_eq!(
        editor_scoped,
        vec![101],
        "editor cancellation must not terminate an agent-owned backend"
    );
    let scoped: Vec<i32> = super::cancel_backend_candidates(vec![ordinary, revocable], true)
        .into_iter()
        .map(|backend| backend.pid)
        .collect();
    assert_eq!(
        scoped,
        vec![202],
        "agent Stop must not terminate the user's ordinary editor backend"
    );
}

#[tokio::test]
async fn backend_guard_removes_pid_even_when_pool_registry_is_write_locked() {
    let connector = PostgresConnector::new();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy("postgres://127.0.0.1:1/none")
        .expect("lazy pool does not connect");
    let handle_id = 9;
    connector.pools.write().await.insert(
        handle_id,
        super::PoolEntry {
            changes: Default::default(),
            pool,
            query_timeout: Duration::from_secs(1),
            max_rows: 10,
            readonly: false,
            active_backends: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            open_session: crate::transaction_session::SessionSlot::default(),
        },
    );
    let guard = connector
        .track_backend(handle_id, 4343, true)
        .await
        .expect("backend published");
    let write_guard = connector.pools.write().await;
    drop(guard);
    drop(write_guard);

    let handle = ConnectionHandle::new(handle_id);
    connector
        .cancel_revocable(&handle)
        .await
        .expect("dropped backend must not remain as a stale revocable pid");
}

#[test]
fn cancel_reports_backends_pg_cancel_backend_refused() {
    // `pg_cancel_backend` returning false (backend gone or role lacks pg_signal_backend)
    // must not read as a successful cancel (#481).
    let error = super::cancel_failures(vec![123, 456]).expect_err("refused pids must fail");
    let message = error.to_string();
    assert!(message.contains("123"), "names the refused pid: {message}");
    assert!(message.contains("456"), "names every refused pid: {message}");
    assert!(message.contains("cancel"), "identifies the failed action: {message}");
}

#[test]
fn cancel_with_no_refused_backends_succeeds() {
    assert!(super::cancel_failures(Vec::new()).is_ok());
}

#[test]
fn owned_cancel_reads_pg_cancel_backend_result() {
    // No live server in unit tests: check the shipped function fetches the boolean and
    // routes refused pids through the aggregation helper instead of execute().
    let source = include_str!("../connector.rs");
    let start = source
        .find("async fn cancel_matching(")
        .expect("owned cancel implementation");
    let rest = &source[start..];
    let end = rest.find("\n    async fn ").expect("next trait fn follows");
    let body = &rest[..end];
    assert!(
        body.contains("SELECT pg_cancel_backend($1)"),
        "normal cancellation fetches the bool"
    );
    assert!(
        body.contains("SELECT pg_terminate_backend($1)"),
        "revocable agent cancellation terminates an idle backend before it can start"
    );
    let scalar = body.find("query_scalar(statement)").expect("fetches the selected bool");
    let fetch = body.find("fetch_one(&mut control_connection)").expect("reads the row");
    let refused = body.find("cancel_failures(refused)").expect("aggregation is wired in");
    assert!(scalar < fetch && fetch < refused);
    assert!(
        body.contains("PgConnection::connect_with(&connect_options)"),
        "cancellation uses an independent control connection rather than waiting behind a saturated pool"
    );
    assert!(!body.contains(".execute(&pool)"), "execute() hides a false result");
}

#[tokio::test]
async fn postgres_execute_parameterized_transaction_unconnected_handle_fails_validation() {
    let connector = PostgresConnector::new();
    let failure = connector
        .execute_parameterized_transaction(&ConnectionHandle::new(99), &[])
        .await
        .expect_err("unconnected handle must return failure");

    assert_eq!(failure.phase, db_pro_core::ports::TransactionFailurePhase::Validation);
    assert_eq!(failure.statement_index, 0);
    assert_eq!(
        failure.outcome,
        db_pro_core::ports::TransactionFailureOutcome::NotStarted
    );
}

fn postgres_live_fixture() -> Option<(ConnectionConfig, String)> {
    let required = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
    Some((
        ConnectionConfig {
            name: "postgres cancellation-order fixture".to_owned(),
            host: required("DB_PRO_TEST_PG_HOST")?,
            port: required("DB_PRO_TEST_PG_PORT")?.parse().expect("valid PostgreSQL port"),
            database: required("DB_PRO_TEST_PG_DATABASE")?,
            username: required("DB_PRO_TEST_PG_USERNAME")?,
            driver: DriverType::Postgres,
            ssl_mode: SslMode::Disable,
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
        required("DB_PRO_TEST_PG_PASSWORD")?,
    ))
}

async fn postgres_lock_wait_repro(cancel_before_drop: bool) -> Option<bool> {
    let Some((config, password)) = postgres_live_fixture() else {
        eprintln!("skipping PostgreSQL cancellation-order proof: DB_PRO_TEST_PG_* fixture is not configured");
        return None;
    };
    let connector = std::sync::Arc::new(PostgresConnector::new());
    let handle = connector
        .connect(&config, &password)
        .await
        .expect("postgres fixture connects");
    let pool = connector.get_pool(&handle).await.expect("fixture pool");
    let table = format!("cancel_order_{}", uuid::Uuid::new_v4().simple());
    let mut locker = pool.acquire().await.expect("locker connection");
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE TABLE {table} (id INTEGER)")))
        .execute(&mut *locker)
        .await
        .expect("victim table");
    sqlx::query("BEGIN")
        .execute(&mut *locker)
        .await
        .expect("lock transaction");
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "LOCK TABLE {table} IN ACCESS EXCLUSIVE MODE"
    )))
    .execute(&mut *locker)
    .await
    .expect("victim lock");

    let executing = std::sync::Arc::clone(&connector);
    let drop_sql = format!("DROP TABLE {table}");
    let revocation = ExecutionRevocation::default();
    let task_revocation = revocation.clone();
    let drop_task = tokio::spawn(async move {
        if cancel_before_drop {
            let _ = executing
                .execute_with_revocation(&handle, &drop_sql, &[], Some(task_revocation))
                .await;
        } else {
            let _ = executing.execute(&handle, &drop_sql, &[]).await;
        }
    });

    let mut waiting = false;
    for _ in 0..100 {
        waiting = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE wait_event_type = 'Lock' AND query LIKE '%' || $1 || '%')",
        )
        .bind(&table)
        .fetch_one(&pool)
        .await
        .expect("pg_stat_activity probe");
        if waiting {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        waiting,
        "DROP must be blocked on the victim table lock before cancellation"
    );

    if cancel_before_drop {
        revocation.revoke();
        connector
            .cancel_revocable(&handle)
            .await
            .expect("revocable backend cancel is sent before the future drops");
        drop_task.abort();
    } else {
        drop_task.abort();
        let _ = drop_task.await;
        tokio::time::sleep(Duration::from_millis(25)).await;
        connector
            .cancel(&handle)
            .await
            .expect("drop-first ordering sees no active backend and reports success");
    }

    sqlx::query("COMMIT")
        .execute(&mut *locker)
        .await
        .expect("release victim lock");
    tokio::time::sleep(Duration::from_millis(100)).await;
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = 'public' AND table_name = $1)",
    )
    .bind(&table)
    .fetch_one(&pool)
    .await
    .expect("victim existence probe");
    let _ = sqlx::query(sqlx::AssertSqlSafe(format!("DROP TABLE IF EXISTS {table}")))
        .execute(&mut *locker)
        .await;
    drop(locker);
    connector.disconnect(&handle).await.expect("fixture disconnect");
    Some(exists)
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL fixture configured with DB_PRO_TEST_PG_*"]
async fn postgres_lock_wait_negative_control_drop_without_backend_cancel_commits_live() {
    if let Some(exists) = postgres_lock_wait_repro(false).await {
        assert!(
            !exists,
            "negative control: dropping the client future without backend cancellation allows the locked DROP to commit"
        );
    }
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL fixture configured with DB_PRO_TEST_PG_*"]
async fn postgres_cancel_before_drop_prevents_locked_drop_commit_live() {
    if let Some(exists) = postgres_lock_wait_repro(true).await {
        assert!(
            exists,
            "backend cancellation before dropping the client future must prevent the locked DROP"
        );
    }
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL fixture configured with DB_PRO_TEST_PG_*"]
async fn postgres_revocation_after_pool_wait_prevents_new_drop_execution_live() {
    let Some((config, password)) = postgres_live_fixture() else {
        eprintln!("skipping PostgreSQL pool-wait revocation proof: DB_PRO_TEST_PG_* fixture is not configured");
        return;
    };
    let connector = std::sync::Arc::new(PostgresConnector::new());
    let handle = connector
        .connect(&config, &password)
        .await
        .expect("postgres fixture connects");
    let pool = connector.get_pool(&handle).await.expect("fixture pool");
    let table = format!("cancel_pool_wait_{}", uuid::Uuid::new_v4().simple());
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE TABLE {table} (id INTEGER)")))
        .execute(&pool)
        .await
        .expect("victim table");

    // Occupy the whole small desktop pool so the revocable DROP is still waiting
    // for a connection when Stop revokes it. This is the exact snapshot race from
    // the security review: cancellation sees no backend pid yet.
    let mut held = Vec::new();
    for _ in 0..5 {
        held.push(pool.acquire().await.expect("held pool connection"));
    }
    let revocation = ExecutionRevocation::default();
    let task_revocation = revocation.clone();
    let executing = std::sync::Arc::clone(&connector);
    let drop_handle = handle;
    let drop_sql = format!("DROP TABLE {table}");
    let drop_task = tokio::spawn(async move {
        executing
            .execute_with_revocation(&drop_handle, &drop_sql, &[], Some(task_revocation))
            .await
    });
    for _ in 0..100 {
        if revocation.validation_count() > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert!(
        revocation.validation_count() > 0,
        "the task must pass initial validation before Stop revokes it"
    );

    revocation.revoke();
    connector
        .cancel(&handle)
        .await
        .expect("cancellation with no published backend is vacuously successful");
    drop(held.drain(..).next().expect("release one pool connection"));

    let outcome = drop_task.await.expect("revocable drop task joins");
    assert!(
        matches!(outcome, Err(DbError::QueryCancelled)),
        "revocation after pool acquisition must stop the DROP before dispatch: {outcome:?}"
    );
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = 'public' AND table_name = $1)",
    )
    .bind(&table)
    .fetch_one(&pool)
    .await
    .expect("victim existence probe");
    assert!(
        exists,
        "revoked DROP must not execute after acquiring a pooled connection"
    );
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP TABLE IF EXISTS {table}")))
        .execute(&pool)
        .await
        .expect("victim cleanup");
    drop(held);
    connector.disconnect(&handle).await.expect("fixture disconnect");
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL fixture configured with DB_PRO_TEST_PG_*"]
async fn postgres_revocation_after_pool_wait_prevents_returning_mutation_live() {
    let Some((config, password)) = postgres_live_fixture() else {
        eprintln!(
            "skipping PostgreSQL returning-mutation revocation proof: DB_PRO_TEST_PG_* fixture is not configured"
        );
        return;
    };
    let connector = std::sync::Arc::new(PostgresConnector::new());
    let handle = connector
        .connect(&config, &password)
        .await
        .expect("postgres fixture connects");
    let pool = connector.get_pool(&handle).await.expect("fixture pool");
    let table = format!("cancel_returning_{}", uuid::Uuid::new_v4().simple());
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE TABLE {table} (id INTEGER)")))
        .execute(&pool)
        .await
        .expect("victim table");
    sqlx::query(sqlx::AssertSqlSafe(format!("INSERT INTO {table} VALUES (1)")))
        .execute(&pool)
        .await
        .expect("victim row");

    let mut held = Vec::new();
    for _ in 0..5 {
        held.push(pool.acquire().await.expect("held pool connection"));
    }
    let revocation = ExecutionRevocation::default();
    let task_revocation = revocation.clone();
    let executing = std::sync::Arc::clone(&connector);
    let query_handle = handle;
    let sql = format!("DELETE FROM {table} WHERE id = 1 RETURNING id");
    let query_task = tokio::spawn(async move {
        executing
            .query_with_revocation(&query_handle, &sql, &[], Some(task_revocation))
            .await
    });
    for _ in 0..100 {
        if revocation.validation_count() > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert!(
        revocation.validation_count() > 0,
        "the returning mutation must pass initial validation before Stop revokes it"
    );

    revocation.revoke();
    connector
        .cancel(&handle)
        .await
        .expect("cancellation with no published backend is vacuously successful");
    drop(held.drain(..).next().expect("release one pool connection"));

    let outcome = query_task.await.expect("revocable returning mutation joins");
    assert!(
        matches!(outcome, Err(DbError::QueryCancelled)),
        "revocation after pool acquisition must stop DELETE RETURNING before dispatch: {outcome:?}"
    );
    let remaining: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
        .fetch_one(&pool)
        .await
        .expect("victim row count");
    assert_eq!(remaining, 1, "revoked DELETE RETURNING must not execute");
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP TABLE IF EXISTS {table}")))
        .execute(&pool)
        .await
        .expect("victim cleanup");
    drop(held);
    connector.disconnect(&handle).await.expect("fixture disconnect");
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL fixture configured with DB_PRO_TEST_PG_*"]
async fn postgres_revocation_after_pool_wait_prevents_transactional_drop_commit_live() {
    let Some((config, password)) = postgres_live_fixture() else {
        eprintln!("skipping PostgreSQL transactional pool-wait proof: DB_PRO_TEST_PG_* fixture is not configured");
        return;
    };
    let connector = std::sync::Arc::new(PostgresConnector::new());
    let handle = connector
        .connect(&config, &password)
        .await
        .expect("postgres fixture connects");
    let pool = connector.get_pool(&handle).await.expect("fixture pool");
    let suffix = uuid::Uuid::new_v4().simple();
    let table_a = format!("cancel_tx_a_{suffix}");
    let table_b = format!("cancel_tx_b_{suffix}");
    for table in [&table_a, &table_b] {
        sqlx::query(sqlx::AssertSqlSafe(format!("CREATE TABLE {table} (id INTEGER)")))
            .execute(&pool)
            .await
            .expect("victim table");
    }

    let mut held = Vec::new();
    for _ in 0..5 {
        held.push(pool.acquire().await.expect("held pool connection"));
    }
    let revocation = ExecutionRevocation::default();
    let task_revocation = revocation.clone();
    let executing = std::sync::Arc::clone(&connector);
    let drop_handle = handle;
    let statements = vec![format!("DROP TABLE {table_a}"), format!("DROP TABLE {table_b}")];
    let read_statements = vec![false, false];
    let drop_task = tokio::spawn(async move {
        executing
            .execute_transaction_with_revocation(&drop_handle, &statements, &read_statements, Some(task_revocation))
            .await
    });
    for _ in 0..100 {
        if revocation.validation_count() > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert!(
        revocation.validation_count() > 0,
        "the task must pass initial validation before Stop revokes it"
    );

    revocation.revoke();
    connector
        .cancel(&handle)
        .await
        .expect("cancellation with no published backend is vacuously successful");
    drop(held.drain(..).next().expect("release one pool connection"));

    let outcome = drop_task.await.expect("revocable transaction task joins");
    let failure = outcome.expect_err("revoked transaction must not execute");
    assert!(matches!(failure.error, DbError::QueryCancelled));
    assert_eq!(
        failure.outcome,
        db_pro_core::ports::TransactionFailureOutcome::RolledBack
    );
    for table in [&table_a, &table_b] {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = 'public' AND table_name = $1)",
        )
        .bind(table)
        .fetch_one(&pool)
        .await
        .expect("victim existence probe");
        assert!(exists, "revoked transactional DROP must not execute for {table}");
    }
    for table in [&table_a, &table_b] {
        sqlx::query(sqlx::AssertSqlSafe(format!("DROP TABLE IF EXISTS {table}")))
            .execute(&pool)
            .await
            .expect("victim cleanup");
    }
    drop(held);
    connector.disconnect(&handle).await.expect("fixture disconnect");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires a disposable PostgreSQL fixture configured with DB_PRO_TEST_PG_*"]
async fn postgres_revocation_after_pool_wait_prevents_explain_dispatch_live() {
    let Some((config, password)) = postgres_live_fixture() else {
        eprintln!("skipping PostgreSQL explain revocation proof: DB_PRO_TEST_PG_* fixture is not configured");
        return;
    };
    let connector = std::sync::Arc::new(PostgresConnector::new());
    let handle = connector
        .connect(&config, &password)
        .await
        .expect("postgres fixture connects");
    let pool = connector.get_pool(&handle).await.expect("fixture pool");
    let mut held = Vec::new();
    for _ in 0..5 {
        held.push(pool.acquire().await.expect("held pool connection"));
    }
    let revocation = ExecutionRevocation::default();
    let task_revocation = revocation.clone();
    let executing = std::sync::Arc::clone(&connector);
    let explain_task = tokio::spawn(async move {
        executing
            .explain_with_revocation(&handle, "SELECT 1", &[], false, Some(task_revocation))
            .await
    });
    for _ in 0..100 {
        if revocation.validation_count() > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert!(revocation.validation_count() > 0);

    revocation.revoke();
    drop(held.drain(..).next().expect("release one pool connection"));
    let outcome = explain_task.await.expect("revocable explain task joins");
    assert!(
        matches!(outcome, Err(DbError::QueryCancelled)),
        "revocation after pool acquisition must stop EXPLAIN before dispatch: {outcome:?}"
    );
    assert!(
        revocation.validation_count() > 1,
        "EXPLAIN must validate again after waiting for its backend"
    );
    drop(held);
    connector.disconnect(&handle).await.expect("fixture disconnect");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires a disposable PostgreSQL fixture configured with DB_PRO_TEST_PG_*"]
async fn postgres_mid_statement_transaction_revocation_rolls_back_live() {
    let Some((config, password)) = postgres_live_fixture() else {
        eprintln!("skipping PostgreSQL mid-statement transaction proof: DB_PRO_TEST_PG_* fixture is not configured");
        return;
    };
    let connector = std::sync::Arc::new(PostgresConnector::new());
    let handle = connector
        .connect(&config, &password)
        .await
        .expect("postgres fixture connects");
    let pool = connector.get_pool(&handle).await.expect("fixture pool");
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let victim = format!("cancel_tx_victim_{suffix}");
    let gate = format!("cancel_tx_gate_{suffix}");
    let mut locker = pool.acquire().await.expect("locker connection");
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE TABLE {victim} (id INTEGER)")))
        .execute(&mut *locker)
        .await
        .expect("victim table");
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE TABLE {gate} (id INTEGER)")))
        .execute(&mut *locker)
        .await
        .expect("gate table");
    sqlx::query("BEGIN")
        .execute(&mut *locker)
        .await
        .expect("lock transaction");
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "LOCK TABLE {gate} IN ACCESS EXCLUSIVE MODE"
    )))
    .execute(&mut *locker)
    .await
    .expect("gate lock");

    let revocation = ExecutionRevocation::default();
    let task_revocation = revocation.clone();
    let executing = std::sync::Arc::clone(&connector);
    let insert_sql = format!("INSERT INTO {victim} VALUES (1)");
    let drop_sql = format!("DROP TABLE {gate}");
    let transaction_task = tokio::spawn(async move {
        executing
            .execute_transaction_with_revocation(
                &handle,
                &[insert_sql, drop_sql],
                &[false, false],
                Some(task_revocation),
            )
            .await
    });
    let mut waiting = false;
    for _ in 0..100 {
        waiting = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE wait_event_type = 'Lock' AND query LIKE '%' || $1 || '%')",
        )
        .bind(&gate)
        .fetch_one(&pool)
        .await
        .expect("pg_stat_activity probe");
        if waiting {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(waiting, "transactional DROP must be blocked before revocation");

    revocation.revoke();
    connector
        .cancel_revocable(&handle)
        .await
        .expect("mid-statement backend cancellation");
    let outcome = transaction_task.await.expect("transaction task joins");
    assert!(
        outcome.is_err(),
        "mid-statement revocation must not commit: {outcome:?}"
    );
    sqlx::query("COMMIT")
        .execute(&mut *locker)
        .await
        .expect("release gate lock");
    tokio::time::sleep(Duration::from_millis(100)).await;

    let victim_rows: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {victim}")))
        .fetch_one(&pool)
        .await
        .expect("victim row probe");
    let gate_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema = 'public' AND table_name = $1)",
    )
    .bind(&gate)
    .fetch_one(&pool)
    .await
    .expect("gate existence probe");
    assert_eq!(
        victim_rows, 0,
        "the interrupted transaction must roll back its earlier insert"
    );
    assert!(gate_exists, "the blocked DROP must not execute");
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP TABLE IF EXISTS {victim}")))
        .execute(&mut *locker)
        .await
        .expect("victim cleanup");
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP TABLE IF EXISTS {gate}")))
        .execute(&mut *locker)
        .await
        .expect("gate cleanup");
    drop(locker);
    connector.disconnect(&handle).await.expect("fixture disconnect");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires a disposable PostgreSQL fixture configured with DB_PRO_TEST_PG_*"]
async fn postgres_revocable_cancel_leaves_editor_backend_running_live() {
    let Some((config, password)) = postgres_live_fixture() else {
        eprintln!("skipping PostgreSQL scoped-cancel proof: DB_PRO_TEST_PG_* fixture is not configured");
        return;
    };
    let connector = std::sync::Arc::new(PostgresConnector::new());
    let handle = connector
        .connect(&config, &password)
        .await
        .expect("postgres fixture connects");

    let ordinary_connector = std::sync::Arc::clone(&connector);
    let ordinary = tokio::spawn(async move { ordinary_connector.query(&handle, "SELECT pg_sleep(2)", &[]).await });
    let revocable_connector = std::sync::Arc::clone(&connector);
    let revocable = tokio::spawn(async move {
        revocable_connector
            .query_with_revocation(&handle, "SELECT pg_sleep(2)", &[], Some(ExecutionRevocation::default()))
            .await
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    connector
        .cancel_revocable(&handle)
        .await
        .expect("scoped cancellation should signal the revocable backend");

    let ordinary_result = ordinary.await.expect("ordinary query task should finish");
    let revocable_result = revocable.await.expect("revocable query task should finish");
    assert!(
        ordinary_result.is_ok(),
        "ordinary editor query must survive scoped agent cancellation: {ordinary_result:?}"
    );
    assert!(
        revocable_result.is_err(),
        "revocable backend should be terminated by scoped cancellation"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires a disposable PostgreSQL fixture configured with DB_PRO_TEST_PG_*"]
async fn postgres_editor_cancel_leaves_revocable_backend_running_live() {
    let Some((config, password)) = postgres_live_fixture() else {
        eprintln!("skipping PostgreSQL editor-scoped cancel proof: DB_PRO_TEST_PG_* fixture is not configured");
        return;
    };
    let connector = std::sync::Arc::new(PostgresConnector::new());
    let handle = connector
        .connect(&config, &password)
        .await
        .expect("postgres fixture connects");

    let ordinary_connector = std::sync::Arc::clone(&connector);
    let ordinary = tokio::spawn(async move { ordinary_connector.query(&handle, "SELECT pg_sleep(2)", &[]).await });
    let revocable_connector = std::sync::Arc::clone(&connector);
    let revocable = tokio::spawn(async move {
        revocable_connector
            .query_with_revocation(&handle, "SELECT pg_sleep(2)", &[], Some(ExecutionRevocation::default()))
            .await
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    connector
        .cancel(&handle)
        .await
        .expect("editor cancellation should signal only the ordinary backend");

    let ordinary_result = ordinary.await.expect("ordinary query task should finish");
    let revocable_result = revocable.await.expect("revocable query task should finish");
    assert!(
        ordinary_result.is_err(),
        "ordinary editor query should be cancelled by editor cancellation"
    );
    assert!(
        revocable_result.is_ok(),
        "agent-owned backend must survive editor cancellation: {revocable_result:?}"
    );
}
#[test]
fn postgres_json_update_compares_json_semantics() {
    let dialect = super::PostgresDialect;
    assert_eq!(
        dialect.update_value_matches("\"payload\"", "$1", "json"),
        "(\"payload\")::jsonb = ($1)::jsonb"
    );
    assert_eq!(dialect.update_value_expression("$1", "json"), "($1)::json");
}

#[test]
fn special_decimals_are_compared_through_a_cast() {
    let operand =
        |value: &str| PostgresDialect.filter_operand("$1", "numeric(10,2)", QueryParam::Decimal(value.to_owned()));
    let (sql, param) = operand("NaN");
    assert_eq!(sql, "CAST(CAST($1 AS TEXT) AS numeric)");
    assert!(matches!(param, QueryParam::Text(text) if text == "NaN"));
    let (sql, param) = operand("1.50");
    assert_eq!(sql, "$1");
    assert!(matches!(param, QueryParam::Decimal(text) if text == "1.50"));
}
