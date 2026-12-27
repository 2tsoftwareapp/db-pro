use super::*;
use db_pro_core::domain::connection::ConnectionEnvironment;

fn live_fixture() -> Option<RedisConnectionConfig> {
    let required = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
    Some(RedisConnectionConfig {
        host: required("DB_PRO_TEST_REDIS_HOST")?,
        port: required("DB_PRO_TEST_REDIS_PORT")?.parse().expect("valid Redis port"),
        username: None,
        database: 0,
        tls: false,
        timeout_ms: 5_000,
    })
}

macro_rules! require_fixture {
    () => {
        match live_fixture() {
            Some(config) => config,
            None => {
                eprintln!("skipping Redis integration test: DB_PRO_TEST_REDIS_* fixture is not configured");
                return;
            }
        }
    };
}

#[tokio::test]
async fn connect_and_disconnect_round_trip() {
    let config = require_fixture!();
    let connector = RedisConnector::new();
    let handle = connector.connect(&config, "").await.expect("connect");
    connector.disconnect(&handle).await.expect("disconnect");
    let error = connector
        .ttl_ms(&handle, "whatever")
        .await
        .expect_err("handle is gone after disconnect");
    assert!(matches!(error, DbError::ConnectionFailed(_)));
}

#[tokio::test]
async fn test_connection_validates_credentials_without_leaving_a_handle() {
    let config = require_fixture!();
    let connector = RedisConnector::new();
    connector.test_connection(&config, "").await.expect("ping succeeds");
}

#[tokio::test]
async fn scan_paginates_with_a_pattern_and_reports_type_and_ttl() {
    let config = require_fixture!();
    let connector = RedisConnector::new();
    let handle = connector.connect(&config, "").await.expect("connect");

    let prefix = format!("dbpro:test:{}", uuid::Uuid::new_v4().simple());
    let mut raw = connector.client(&handle).expect("active client").connection;
    let _: () = redis::cmd("SET")
        .arg(format!("{prefix}:a"))
        .arg("hello")
        .query_async(&mut raw)
        .await
        .expect("seed string key");
    let _: () = redis::cmd("EXPIRE")
        .arg(format!("{prefix}:a"))
        .arg(60)
        .query_async(&mut raw)
        .await
        .expect("set expiry");
    let _: () = redis::cmd("RPUSH")
        .arg(format!("{prefix}:b"))
        .arg("x")
        .arg("y")
        .query_async(&mut raw)
        .await
        .expect("seed list key");

    let mut seen = Vec::new();
    let mut cursor = 0;
    loop {
        let page = connector
            .scan(&handle, cursor, &format!("{prefix}:*"), 10)
            .await
            .expect("scan page");
        seen.extend(page.entries);
        cursor = page.cursor;
        if cursor == 0 {
            break;
        }
    }

    seen.sort_by(|a, b| a.key.cmp(&b.key));
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].key, format!("{prefix}:a"));
    assert_eq!(seen[0].value_type, RedisValueType::String);
    assert!(seen[0].ttl_ms.is_some_and(|ttl| ttl > 0 && ttl <= 60_000));
    assert_eq!(seen[1].key, format!("{prefix}:b"));
    assert_eq!(seen[1].value_type, RedisValueType::List);
    assert_eq!(seen[1].ttl_ms, None);

    let _: () = redis::cmd("DEL")
        .arg(format!("{prefix}:a"))
        .arg(format!("{prefix}:b"))
        .query_async(&mut raw)
        .await
        .expect("cleanup");
}

#[tokio::test]
async fn ttl_ms_reports_no_expiry_and_missing_keys() {
    let config = require_fixture!();
    let connector = RedisConnector::new();
    let handle = connector.connect(&config, "").await.expect("connect");
    let key = format!("dbpro:test:{}", uuid::Uuid::new_v4().simple());

    let missing = connector
        .ttl_ms(&handle, &key)
        .await
        .expect_err("key does not exist yet");
    assert!(matches!(missing, DbError::NotFound(_)));

    let mut raw = connector.client(&handle).expect("active client").connection;
    let _: () = redis::cmd("SET")
        .arg(&key)
        .arg("v")
        .query_async(&mut raw)
        .await
        .expect("seed");

    assert_eq!(connector.ttl_ms(&handle, &key).await.expect("no expiry"), None);

    let _: () = redis::cmd("DEL")
        .arg(&key)
        .query_async(&mut raw)
        .await
        .expect("cleanup");
}

#[tokio::test]
async fn preview_value_round_trips_a_write_and_truncates_long_values() {
    let config = require_fixture!();
    let connector = RedisConnector::new();
    let handle = connector.connect(&config, "").await.expect("connect");
    let key = format!("dbpro:test:{}", uuid::Uuid::new_v4().simple());

    let mut raw = connector.client(&handle).expect("active client").connection;
    let _: () = redis::cmd("SET")
        .arg(&key)
        .arg("round-trip-value")
        .query_async(&mut raw)
        .await
        .expect("seed");

    let preview = connector.preview_value(&handle, &key).await.expect("preview");
    assert_eq!(preview, "round-trip-value");

    let long_key = format!("{key}:long");
    let long_value = "x".repeat(PREVIEW_MAX_LEN + 500);
    let _: () = redis::cmd("SET")
        .arg(&long_key)
        .arg(&long_value)
        .query_async(&mut raw)
        .await
        .expect("seed long value");
    let truncated = connector.preview_value(&handle, &long_key).await.expect("preview");
    assert!(truncated.len() < long_value.len());
    assert!(truncated.ends_with('\u{2026}'));

    let _: () = redis::cmd("DEL")
        .arg(&key)
        .arg(&long_key)
        .query_async(&mut raw)
        .await
        .expect("cleanup");
}

#[tokio::test]
async fn execute_command_blocks_destructive_commands_on_production_and_allows_confirmed_elsewhere() {
    let config = require_fixture!();
    let connector = RedisConnector::new();
    let handle = connector.connect(&config, "").await.expect("connect");
    let key = format!("dbpro:test:{}", uuid::Uuid::new_v4().simple());

    connector
        .execute_command(
            &handle,
            ConnectionEnvironment::Local,
            true,
            &["SET".to_owned(), key.clone(), "v".to_owned()],
        )
        .await
        .expect("SET is not destructive");

    let blocked = connector
        .execute_command(
            &handle,
            ConnectionEnvironment::Production,
            true,
            &["DEL".to_owned(), key.clone()],
        )
        .await
        .expect_err("DEL must be blocked on Production even when confirmed");
    assert!(matches!(blocked, DbError::PermissionDenied(_)));

    let needs_confirm = connector
        .execute_command(
            &handle,
            ConnectionEnvironment::Local,
            false,
            &["DEL".to_owned(), key.clone()],
        )
        .await
        .expect_err("DEL requires confirmation off Production");
    assert!(matches!(needs_confirm, DbError::Validation(_)));

    connector
        .execute_command(
            &handle,
            ConnectionEnvironment::Local,
            true,
            &["DEL".to_owned(), key.clone()],
        )
        .await
        .expect("confirmed DEL off Production succeeds");

    let exists = connector.ttl_ms(&handle, &key).await;
    assert!(
        matches!(exists, Err(DbError::NotFound(_))),
        "key should be gone after DEL"
    );
}

#[tokio::test]
async fn scan_cancels_cleanly_when_the_future_is_dropped() {
    let config = require_fixture!();
    let connector = std::sync::Arc::new(RedisConnector::new());
    let handle = connector.connect(&config, "").await.expect("connect");

    let scanning = std::sync::Arc::clone(&connector);
    let handle_for_scan = handle;
    let task = tokio::spawn(async move { scanning.scan(&handle_for_scan, 0, "*", 10).await });
    task.abort();
    let outcome = task.await;
    assert!(outcome.is_err_and(|error| error.is_cancelled()));

    // The *same* handle's connection must still be usable after an aborted
    // call (#651: cancellation must not poison the shared multiplexed
    // connection) — a fresh test_connection would not prove that.
    connector
        .scan(&handle, 0, "*", 10)
        .await
        .expect("connection still healthy");
}

#[tokio::test]
async fn previews_collections_that_hold_non_utf8_bytes() {
    let config = require_fixture!();
    let connector = RedisConnector::new();
    let handle = connector.connect(&config, "").await.expect("connect");
    let prefix = format!("dbpro:test:{}", uuid::Uuid::new_v4().simple());
    let mut raw = connector.client(&handle).expect("active client").connection;
    let binary: &[u8] = &[0xff, 0xfe];

    for (suffix, command, extra) in [
        ("hash", "HSET", Some("field")),
        ("list", "RPUSH", None),
        ("set", "SADD", None),
        ("zset", "ZADD", Some("1")),
    ] {
        let key = format!("{prefix}:{suffix}");
        let mut seed = redis::cmd(command);
        seed.arg(&key);
        if let Some(extra) = extra {
            seed.arg(extra);
        }
        let _: () = seed.arg(binary).query_async(&mut raw).await.expect("seed");

        let preview = connector.preview_value(&handle, &key).await.expect(command);
        assert!(preview.contains('\u{fffd}'), "{command}: {preview}");

        let _: () = redis::cmd("DEL")
            .arg(&key)
            .query_async(&mut raw)
            .await
            .expect("cleanup");
    }
}

#[tokio::test]
async fn a_padded_command_name_runs_as_the_command_that_was_authorized() {
    let config = require_fixture!();
    let connector = RedisConnector::new();
    let handle = connector.connect(&config, "").await.expect("connect");

    let reply = connector
        .execute_command(&handle, ConnectionEnvironment::Local, false, &[" PING ".to_owned()])
        .await
        .expect("trimmed name runs");
    assert!(reply.contains("PONG"), "{reply}");
}
