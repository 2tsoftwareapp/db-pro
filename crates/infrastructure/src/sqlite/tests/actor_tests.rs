//! Tests for `../actor.rs` (moved out of the source file).
use super::*;

fn memory_actor() -> SqliteActor {
    SqliteActor {
        session: Session::default(),
        conn: rusqlite::Connection::open_in_memory().expect("in-memory sqlite should open"),
    }
}

#[test]
fn batch_refuses_transaction_control_statements() {
    let actor = memory_actor();
    // A COMMIT inside the batch would escape the wrapping transaction and make
    // rollback a no-op — it must be refused before any statement runs (#359).
    let err = actor
        .handle_execute_batch(&[
            "CREATE TABLE a(x)".to_owned(),
            "COMMIT".to_owned(),
            "DROP TABLE a".to_owned(),
        ])
        .expect_err("batch containing COMMIT must be refused");
    assert!(err.to_string().contains("COMMIT"));
    // Nothing was executed: the table does not exist.
    let after = actor.handle_execute_batch(&["SELECT 1 FROM a".to_owned()]);
    assert!(after.is_err());
}

#[test]
fn batch_refuses_begin_and_savepoint() {
    let actor = memory_actor();
    for control in ["BEGIN", "SAVEPOINT s1", "ROLLBACK"] {
        let err = actor
            .handle_execute_batch(&["CREATE TABLE t(x)".to_owned(), control.to_owned()])
            .expect_err("transaction-control statements must be refused");
        assert!(err.to_string().contains("batch refused"));
    }
}

#[test]
fn batch_without_transaction_control_commits_atomically() {
    let actor = memory_actor();
    let total = actor
        .handle_execute_batch(&[
            "CREATE TABLE a(x INTEGER)".to_owned(),
            "INSERT INTO a VALUES (1), (2), (3)".to_owned(),
        ])
        .expect("ordinary batch should succeed");
    assert_eq!(total, 3);
}

#[test]
fn dispatch_guarded_converts_panic_into_internal_error() {
    let actor = memory_actor();
    let result: Result<(), DbError> = dispatch_guarded(&actor, |_| panic!("simulated handler crash"));
    let err = result.expect_err("a panicking handler must surface an error");
    let message = err.to_string();
    assert!(
        message.contains("panic"),
        "error should mention the panic, got: {message}"
    );
    assert!(
        message.contains("simulated handler crash"),
        "panic payload should be preserved, got: {message}"
    );
}

#[tokio::test]
async fn spawn_sets_busy_timeout_on_actor_connection() {
    let handle = SqliteActor::spawn(":memory:").expect("in-memory actor should spawn");
    let rows = handle
        .raw_query("PRAGMA busy_timeout".into(), Vec::new())
        .await
        .expect("pragma read should succeed");
    let value: i64 = rows[0][0].parse().expect("busy_timeout pragma should be numeric");
    assert!(value >= 10_000, "busy_timeout should be at least 10s, got {value}ms");
    handle.shutdown().await;
}

#[tokio::test]
async fn busy_connection_waits_for_competing_writer() {
    // A second connection to the same file would see SQLITE_BUSY instantly
    // without busy_timeout (#493); it must wait for the lock instead.
    let path = std::env::temp_dir().join(format!("dbpro-busy-timeout-{}.db", std::process::id()));
    let path_str = path.to_string_lossy().to_string();

    let holder = rusqlite::Connection::open(&path).expect("holder connection should open");
    holder.execute_batch("CREATE TABLE t(x)").expect("schema setup failed");

    let handle = SqliteActor::spawn(&path_str).expect("actor should spawn");

    // Take an exclusive write lock on the file, then release it after a delay
    // so the actor's insert runs while the lock is still held.
    holder.execute_batch("BEGIN EXCLUSIVE").expect("lock should be taken");
    let releaser = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        drop(holder); // closing the connection rolls back the open lock
    });

    let affected = handle
        .execute_param("INSERT INTO t VALUES (1)".into(), Vec::new())
        .await
        .expect("write must wait for the lock instead of failing busy");
    assert_eq!(affected, 1);

    releaser.join().expect("releaser thread should finish");
    handle.shutdown().await;
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn actor_survives_panicking_command_and_keeps_serving() {
    let handle = SqliteActor::spawn(":memory:").expect("in-memory actor should spawn");

    let (tx, rx) = oneshot::channel();
    handle
        .sender
        .send(handle.work_item(SqliteCommand::Poison { responder: tx }))
        .expect("poison command should be accepted");
    let err = rx
        .await
        .expect("responder should receive a value, not be dropped")
        .expect_err("poisoned command must surface an error");
    assert!(
        err.to_string().contains("panic"),
        "error should mention the panic, got: {err}"
    );

    // The actor thread must still be alive and serving queued commands.
    let rows = handle
        .raw_query("SELECT 1".into(), Vec::new())
        .await
        .expect("actor must keep serving commands after a handler panic");
    assert_eq!(rows[0][0], "1");
    handle.shutdown().await;
}

#[tokio::test]
async fn cancel_revokes_queued_writes_before_sqlite_dispatches_them() {
    let path = std::env::temp_dir().join(format!("dbpro-cancel-queued-{}.db", std::process::id()));
    let path_str = path.to_string_lossy().to_string();
    let _ = std::fs::remove_file(&path);
    let seed = rusqlite::Connection::open(&path).expect("seed connection should open");
    seed.execute_batch("CREATE TABLE blocker(x); CREATE TABLE victim(x);")
        .expect("seed schema should be created");

    let handle = SqliteActor::spawn(&path_str).expect("actor should spawn");
    let holder = rusqlite::Connection::open(&path).expect("lock holder should open");
    holder
        .execute_batch("BEGIN EXCLUSIVE")
        .expect("exclusive lock should be taken");

    let (blocking_tx, blocking_rx) = oneshot::channel();
    handle
        .sender
        .send(handle.work_item(SqliteCommand::ExecuteStatement {
            sql: "INSERT INTO blocker VALUES (1)".to_owned(),
            responder: blocking_tx,
        }))
        .expect("blocking write should be queued");
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;

    let (destructive_tx, destructive_rx) = oneshot::channel();
    handle
        .sender
        .send(handle.work_item(SqliteCommand::ExecuteStatement {
            sql: "DROP TABLE victim".to_owned(),
            responder: destructive_tx,
        }))
        .expect("destructive write should be queued behind the blocking write");

    let cancel_handle = handle.clone();
    let cancel_task = tokio::spawn(async move { cancel_handle.cancel(2_000).await });
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    drop(holder);
    cancel_task
        .await
        .expect("cancellation task should finish")
        .expect("actor should acknowledge cancellation");

    let destructive = destructive_rx
        .await
        .expect("cancelled destructive command should receive a terminal response");
    assert!(matches!(destructive, Err(DbError::QueryCancelled)), "{destructive:?}");
    let _ = blocking_rx.await;

    let check = rusqlite::Connection::open(&path).expect("verification connection should open");
    let victim_exists: i64 = check
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'victim'",
            [],
            |row| row.get(0),
        )
        .expect("victim table lookup should succeed");
    assert_eq!(
        victim_exists, 1,
        "queued destructive SQL must not execute after cancellation"
    );

    handle.shutdown().await;
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn revoked_execution_owner_prevents_queued_destructive_sqlite_dispatch() {
    let path = std::env::temp_dir().join(format!("dbpro-revoked-owner-{}.db", std::process::id()));
    let path_str = path.to_string_lossy().to_string();
    let _ = std::fs::remove_file(&path);
    let seed = rusqlite::Connection::open(&path).expect("seed connection should open");
    seed.execute_batch("CREATE TABLE victim(x)")
        .expect("seed schema should be created");

    let handle = SqliteActor::spawn(&path_str).expect("actor should spawn");
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (blocking_tx, blocking_rx) = oneshot::channel();
    handle
        .sender
        .send(handle.work_item(SqliteCommand::BlockingGate {
            entered: entered_tx,
            release: release_rx,
            responder: blocking_tx,
        }))
        .expect("blocking gate should be queued");
    entered_rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .expect("actor should enter the blocking gate");

    let revocation = ExecutionRevocation::default();
    let (destructive_tx, destructive_rx) = oneshot::channel();
    handle
        .sender
        .send(handle.work_item_with_revocation(
            SqliteCommand::ExecuteStatement {
                sql: "DROP TABLE victim".to_owned(),
                responder: destructive_tx,
            },
            Some(revocation.clone()),
        ))
        .expect("destructive write should be queued behind the blocking gate");

    // Connection invalidation revokes the owner synchronously. The write is
    // already sitting in the actor queue behind a command the actor has
    // started, so this test exercises the execution-boundary check itself.
    revocation.revoke();
    release_tx.send(()).expect("blocking gate should be released");

    let destructive = destructive_rx
        .await
        .expect("revoked destructive command should receive a terminal response");
    assert!(matches!(destructive, Err(DbError::QueryCancelled)), "{destructive:?}");
    assert!(blocking_rx
        .await
        .expect("blocking gate should receive a response")
        .is_ok());

    let check = rusqlite::Connection::open(&path).expect("verification connection should open");
    let victim_exists: i64 = check
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'victim'",
            [],
            |row| row.get(0),
        )
        .expect("victim table lookup should succeed");
    assert_eq!(victim_exists, 1, "revoked queued destructive SQL must not execute");

    handle.shutdown().await;
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn revoked_execution_owner_prevents_queued_sqlite_explain_dispatch() {
    let handle = SqliteActor::spawn(":memory:").expect("in-memory actor should spawn");
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (blocking_tx, blocking_rx) = oneshot::channel();
    handle
        .sender
        .send(handle.work_item(SqliteCommand::BlockingGate {
            entered: entered_tx,
            release: release_rx,
            responder: blocking_tx,
        }))
        .expect("blocking gate should be queued");
    entered_rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .expect("actor should enter the blocking gate");

    let revocation = ExecutionRevocation::default();
    let (explain_tx, explain_rx) = oneshot::channel();
    handle
        .sender
        .send(handle.work_item_with_revocation(
            SqliteCommand::Explain {
                sql: "SELECT 1".to_owned(),
                params: Vec::new(),
                responder: explain_tx,
            },
            Some(revocation.clone()),
        ))
        .expect("explain should be queued behind the blocking gate");
    revocation.revoke();
    release_tx.send(()).expect("blocking gate should be released");

    let explain = explain_rx
        .await
        .expect("revoked explain should receive a terminal response");
    assert!(matches!(explain, Err(DbError::QueryCancelled)), "{explain:?}");
    assert!(blocking_rx
        .await
        .expect("blocking gate should receive a response")
        .is_ok());
    handle.shutdown().await;
}

#[tokio::test]
async fn queued_revoked_transaction_on_caller_open_transaction_reports_left_open() {
    let handle = SqliteActor::spawn(":memory:").expect("in-memory actor should spawn");
    handle
        .execute_param_with_timeout("BEGIN".to_owned(), Vec::new(), 1000)
        .await
        .expect("caller transaction should open");
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (blocking_tx, blocking_rx) = oneshot::channel();
    handle
        .sender
        .send(handle.work_item(SqliteCommand::BlockingGate {
            entered: entered_tx,
            release: release_rx,
            responder: blocking_tx,
        }))
        .expect("blocking gate should be queued");
    entered_rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .expect("actor should enter the blocking gate");

    let revocation = ExecutionRevocation::default();
    let (transaction_tx, transaction_rx) = oneshot::channel();
    handle
        .sender
        .send(handle.work_item_with_revocation(
            SqliteCommand::ExecuteTransaction {
                statements: vec!["CREATE TABLE queued_victim(x)".to_owned()],
                read_statements: vec![false],
                max_rows: 1000,
                progress: None,
                responder: transaction_tx,
            },
            Some(revocation.clone()),
        ))
        .expect("transaction should be queued behind the blocking gate");
    revocation.revoke();
    release_tx.send(()).expect("blocking gate should be released");

    let failure = transaction_rx
        .await
        .expect("revoked transaction should receive a terminal response")
        .expect_err("revoked transaction must fail closed");
    assert_eq!(failure.outcome, TransactionFailureOutcome::LeftOpen);
    assert!(matches!(failure.error, DbError::QueryCancelled));
    assert!(blocking_rx
        .await
        .expect("blocking gate should receive a response")
        .is_ok());
    handle
        .execute_param_with_timeout("ROLLBACK".to_owned(), Vec::new(), 1000)
        .await
        .expect("caller transaction should roll back");
    handle.shutdown().await;
}

#[test]
fn revoked_transaction_on_caller_open_transaction_reports_left_open() {
    let mut actor = memory_actor();
    actor
        .handle_execute_batch(&["CREATE TABLE victim(x)".to_owned()])
        .expect("victim table should be created");
    actor.conn.execute_batch("BEGIN").expect("caller transaction opens");
    let revocation = ExecutionRevocation::default();
    revocation.revoke();

    let failure = actor
        .handle_execute_transaction(
            &["DROP TABLE victim".to_owned()],
            &[false],
            1000,
            Some(revocation),
            None,
        )
        .expect_err("revoked joined transaction must fail closed");

    assert_eq!(failure.phase, TransactionFailurePhase::Statement);
    assert_eq!(failure.statement_index, 0);
    assert_eq!(failure.outcome, TransactionFailureOutcome::LeftOpen);
    assert!(matches!(failure.error, DbError::QueryCancelled));
    assert!(
        !actor.conn.is_autocommit(),
        "the caller-owned transaction must remain open for the caller to resolve"
    );
    let victim_exists: i64 = actor
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'victim'",
            [],
            |row| row.get(0),
        )
        .expect("victim probe should succeed");
    assert_eq!(victim_exists, 1, "the revoked DROP must not execute");
    actor.conn.execute_batch("ROLLBACK").expect("test transaction rollback");
}

#[test]
fn revoked_single_statement_is_interrupted_before_completion() {
    let mut actor = memory_actor();
    actor
        .handle_execute_batch(&["CREATE TABLE log_rows(x)".to_owned()])
        .expect("log table should be created");
    let revocation = ExecutionRevocation::default();
    let revoker = {
        let revocation = revocation.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(5));
            revocation.revoke();
        })
    };
    let (tx, mut rx) = oneshot::channel();
    actor.dispatch_operation(
        SqliteCommand::ExecuteStatementParam {
            sql: "WITH RECURSIVE cnt(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM cnt WHERE x < 1000000) INSERT INTO log_rows SELECT x FROM cnt".to_owned(),
            params: Vec::new(),
            responder: tx,
        },
        Some(revocation),
    );
    revoker.join().expect("revoker thread should finish");
    let result = rx.try_recv().expect("statement should receive a terminal response");
    assert!(matches!(result, Err(DbError::QueryCancelled)), "{result:?}");
    let rows: i64 = actor
        .conn
        .query_row("SELECT COUNT(*) FROM log_rows", [], |row| row.get(0))
        .expect("log count should succeed");
    assert_eq!(rows, 0, "an interrupted autocommit statement must not partially apply");
}

#[test]
fn revoked_transaction_interrupts_active_statement_and_rolls_back() {
    let mut actor = memory_actor();
    actor
        .handle_execute_batch(&[
            "CREATE TABLE victim(x)".to_owned(),
            "CREATE TABLE log_rows(x)".to_owned(),
        ])
        .expect("transaction victim tables should be created");
    let revocation = ExecutionRevocation::default();
    let sql_revocation = revocation.clone();
    actor
        .conn
        .create_scalar_function(
            "revoke_in_test",
            0,
            rusqlite::functions::FunctionFlags::default(),
            move |_| {
                sql_revocation.revoke();
                Ok(0)
            },
        )
        .expect("test revocation function should register");
    let statements = vec![
        "INSERT INTO log_rows VALUES (0)".to_owned(),
        "WITH RECURSIVE cnt(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM cnt WHERE x < 1000000) INSERT INTO log_rows SELECT x FROM cnt WHERE revoke_in_test() = 0".to_owned(),
        "DROP TABLE victim".to_owned(),
    ];
    let (result, keep_running) =
        dispatch_transaction_guarded(&mut actor, statements.len(), Some(&revocation), |actor| {
            actor.handle_execute_transaction(
                &statements,
                &[false, false, false],
                1000,
                Some(revocation.clone()),
                None,
            )
        });
    assert!(keep_running);
    let failure = result.expect_err("revocation during the first statement must interrupt execution");
    assert_eq!(failure.phase, TransactionFailurePhase::Statement);
    assert_eq!(failure.statement_index, 1);
    assert_eq!(failure.outcome, TransactionFailureOutcome::RolledBack);
    assert!(matches!(failure.error, DbError::QueryCancelled));

    let victim_exists: i64 = actor
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'victim'",
            [],
            |row| row.get(0),
        )
        .expect("victim lookup should succeed");
    let log_rows: i64 = actor
        .conn
        .query_row("SELECT COUNT(*) FROM log_rows", [], |row| row.get(0))
        .expect("log count should succeed");
    assert_eq!(victim_exists, 1, "the destructive statement must not execute");
    assert_eq!(log_rows, 0, "the first statement must be rolled back");
}

#[test]
fn interrupted_statement_in_caller_open_transaction_reports_actual_transaction_state() {
    let mut actor = memory_actor();
    actor
        .handle_execute_batch(&["CREATE TABLE log_rows(x)".to_owned()])
        .expect("log table should be created");
    actor.conn.execute_batch("BEGIN").expect("caller transaction opens");
    let revocation = ExecutionRevocation::default();
    let sql_revocation = revocation.clone();
    actor
        .conn
        .create_scalar_function(
            "revoke_in_open_test",
            0,
            rusqlite::functions::FunctionFlags::default(),
            move |_| {
                sql_revocation.revoke();
                Ok(0)
            },
        )
        .expect("test revocation function should register");
    let statements = vec![
        "WITH RECURSIVE cnt(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM cnt WHERE x < 1000000) INSERT INTO log_rows SELECT x FROM cnt WHERE revoke_in_open_test() = 0"
            .to_owned(),
    ];
    let (result, keep_running) =
        dispatch_transaction_guarded(&mut actor, statements.len(), Some(&revocation), |actor| {
            actor.handle_execute_transaction(&statements, &[false], 1000, Some(revocation.clone()), None)
        });
    assert!(keep_running);
    let failure = result.expect_err("interrupted joined transaction must fail");

    if actor.conn.is_autocommit() {
        assert_eq!(failure.outcome, TransactionFailureOutcome::RolledBack);
    } else {
        assert_eq!(failure.outcome, TransactionFailureOutcome::LeftOpen);
        actor.conn.execute_batch("ROLLBACK").expect("test transaction rollback");
    }
    assert!(matches!(failure.error, DbError::QueryCancelled));
}

#[test]
fn trigger_body_is_one_unit_for_the_batch_splitter() {
    // #586: the body's inner `;` are not statement boundaries. Splitting them out
    // used to hand a bare `END` to the engine, which the transaction-control
    // guard then refused ("END cannot run inside an atomic batch").
    let trigger = "CREATE TRIGGER trg AFTER INSERT ON t BEGIN UPDATE t SET b = 'x'; INSERT INTO log VALUES (1); END";
    let units = expand_batch_units(trigger);
    assert_eq!(units.len(), 1, "{units:?}");
    assert!(units[0].starts_with("CREATE TRIGGER"), "{units:?}");
    assert!(units[0].trim_end().ends_with("END"), "{units:?}");
}

#[test]
fn existing_mode_refuses_a_missing_file_without_creating_it() {
    // #597: a mistyped path must not become an empty database.
    let path = std::env::temp_dir().join(format!("dbpro-missing-{}.db", std::process::id()));
    let path_str = path.to_string_lossy().to_string();
    let _ = std::fs::remove_file(&path);

    let error = open_connection(&path_str, SqliteOpenMode::Existing).expect_err("a missing file must not be created");
    assert!(error.to_string().contains("does not exist"), "{error}");
    assert!(!path.exists(), "no file may be created");
}

#[test]
fn create_if_missing_mode_still_creates_the_file() {
    let path = std::env::temp_dir().join(format!("dbpro-create-{}.db", std::process::id()));
    let path_str = path.to_string_lossy().to_string();
    let _ = std::fs::remove_file(&path);

    open_connection(&path_str, SqliteOpenMode::CreateIfMissing).expect("explicit creation is allowed");
    assert!(path.exists(), "the file is created on request");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn read_only_mode_rejects_writes_at_the_engine() {
    // #588: the statement classifier is a UX layer; SQLite itself must refuse.
    let path = std::env::temp_dir().join(format!("dbpro-readonly-{}.db", std::process::id()));
    let path_str = path.to_string_lossy().to_string();
    let _ = std::fs::remove_file(&path);
    rusqlite::Connection::open(&path)
        .expect("seed connection")
        .execute_batch("CREATE TABLE t(x); INSERT INTO t VALUES (1);")
        .expect("seed schema");

    let conn = open_connection(&path_str, SqliteOpenMode::ReadOnly).expect("read-only open");
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM t", [], |row| row.get(0))
        .expect("reads work");
    assert_eq!(count, 1);
    let write = conn.execute_batch("INSERT INTO t VALUES (2)");
    assert!(write.is_err(), "read-only connection must refuse the write");
    drop(conn);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn batch_creates_a_trigger_whose_body_contains_semicolons() {
    // End-to-end form of #586: the whole batch runs inside one transaction.
    let actor = memory_actor();
    actor
        .handle_execute_batch(&["CREATE TABLE t(a INTEGER, b TEXT)".to_owned()])
        .expect("table setup");
    let total = actor
        .handle_execute_batch(&[
            "CREATE TRIGGER trg AFTER INSERT ON t BEGIN UPDATE t SET b = 'x'; INSERT INTO t(a) VALUES (new.a + 100); END"
                .to_owned(),
        ])
        .expect("trigger creation must succeed");
    // Creating a table and a trigger changes no rows.
    assert_eq!(total, 0);
    let trigger_exists: i64 = actor
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger' AND name = 'trg'",
            [],
            |row| row.get(0),
        )
        .expect("inspect sqlite_master");
    assert_eq!(trigger_exists, 1);
}

#[test]
fn computed_columns_infer_numeric_types_from_result_cells() {
    let actor = memory_actor();
    actor
        .handle_execute_batch(&[
            "CREATE TABLE orders (id INTEGER PRIMARY KEY, region TEXT, total_cents INTEGER)".to_owned(),
            "INSERT INTO orders (region, total_cents) VALUES ('North America', 12450), ('North America', 18000)"
                .to_owned(),
        ])
        .expect("seed orders");

    let result = actor
        .handle_execute(
            "SELECT region, COUNT(id) AS orders, ROUND(SUM(total_cents) / 100.0, 2) AS revenue FROM orders GROUP BY region",
            &[],
            100,
        )
        .expect("aggregate query should succeed");

    assert_eq!(result.columns.len(), 3);
    assert_eq!(result.columns[0].data_type, "TEXT");
    assert_eq!(result.columns[1].data_type, "INTEGER");
    assert_eq!(result.columns[2].data_type, "REAL");
}
