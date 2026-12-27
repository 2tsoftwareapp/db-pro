use super::*;

use db_pro_core::domain::connection::{ConnectionConfig, DriverType};

async fn test_runtime() -> (std::sync::Arc<DbProRuntime>, String) {
    let id = uuid::Uuid::new_v4();
    let app = DbProRuntime::new(std::env::temp_dir().join(format!("db-pro-mcp-test-{id}")))
        .await
        .expect("runtime initializes");
    let database = std::env::temp_dir().join(format!("db-pro-mcp-test-{id}.sqlite"));
    std::fs::File::create(&database).expect("empty database file");
    let config = ConnectionConfig {
        name: "mcp".to_owned(),
        driver: DriverType::SQLite,
        database: database.to_string_lossy().into_owned(),
        ..Default::default()
    };
    let created = app
        .connection_api()
        .create_detail(config, "")
        .await
        .expect("connection is created");
    let connection_id = created.id.to_string();
    app.connection_api().connect(&connection_id).await.expect("connects");
    (app, connection_id)
}

fn session<'a>(app: &'a DbProRuntime, connection_id: &'a str) -> Session<'a> {
    Session {
        app,
        connection_id,
        driver: DriverType::SQLite,
        tool_defs: tools::definitions(),
        timeout: Duration::from_secs(5),
        max_rows: 10,
        client_name: String::from("unknown"),
    }
}

#[tokio::test]
async fn answers_the_protocol_methods() {
    let (app, id) = test_runtime().await;
    let mut session = session(&app, &id);

    let response = session
        .respond_to_line(r#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"ide"}}}"#)
        .await
        .expect("initialize is answered");
    assert_eq!(response["result"]["serverInfo"]["name"], "db-pro-mcp");
    assert_eq!(session.client_name, "ide");

    assert_eq!(
        session
            .respond_to_line(r#"{"method":"notifications/initialized"}"#)
            .await,
        None
    );

    let response = session
        .respond_to_line(r#"{"id":2,"method":"ping"}"#)
        .await
        .expect("ping");
    assert_eq!(response["result"], json!({}));

    let response = session
        .respond_to_line(r#"{"id":3,"method":"tools/list"}"#)
        .await
        .expect("list");
    assert_eq!(response["result"]["tools"].as_array().map(Vec::len), Some(4));
}

#[tokio::test]
async fn distinguishes_bad_json_from_a_bad_request() {
    let (app, id) = test_runtime().await;
    let mut session = session(&app, &id);

    let response = session.respond_to_line("{not json").await.expect("error");
    assert_eq!(response["error"]["code"], protocol::PARSE_ERROR);

    let response = session.respond_to_line(r#"{"id":7}"#).await.expect("error");
    assert_eq!(response["error"]["code"], protocol::INVALID_REQUEST);
    assert_eq!(response["id"], 7);
}

#[tokio::test]
async fn a_failed_tool_call_is_reported_in_the_result_envelope() {
    let (app, id) = test_runtime().await;
    let mut session = session(&app, &id);

    for line in [
        r#"{"id":1,"method":"tools/call","params":{"name":"run_readonly_query","arguments":{"sql":"DELETE FROM t"}}}"#,
        r#"{"id":2,"method":"tools/call","params":{"name":"no_such_tool"}}"#,
    ] {
        let response = session.respond_to_line(line).await.expect("answered");
        assert_eq!(response["result"]["isError"], true, "{response}");
    }
}

#[tokio::test]
async fn multi_statement_input_is_refused_by_both_sql_tools() {
    let (app, id) = test_runtime().await;
    let mut session = session(&app, &id);

    for line in [
        r#"{"id":1,"method":"tools/call","params":{"name":"run_readonly_query","arguments":{"sql":"SELECT 1; DELETE FROM t"}}}"#,
        r#"{"id":2,"method":"tools/call","params":{"name":"explain_query","arguments":{"sql":"SELECT 1; DELETE FROM t"}}}"#,
    ] {
        let response = session.respond_to_line(line).await.expect("answered");
        let text = response["result"]["content"][0]["text"].as_str().unwrap_or_default();
        assert!(text.contains("multi-statement"), "{response}");
    }
}

#[tokio::test]
async fn a_timed_out_statement_is_cancelled_and_frees_the_connection() {
    let (app, id) = test_runtime().await;
    let mut session = session(&app, &id);
    session.timeout = Duration::from_millis(300);
    let endless = r#"{"id":1,"method":"tools/call","params":{"name":"run_readonly_query","arguments":{"sql":"WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n) SELECT count(*) FROM n"}}}"#;

    let response = session.respond_to_line(endless).await.expect("answered");
    let text = response["result"]["content"][0]["text"].as_str().unwrap_or_default();
    assert_eq!(text, "query timed out after 300ms");

    session.timeout = Duration::from_secs(5);
    let next =
        r#"{"id":2,"method":"tools/call","params":{"name":"run_readonly_query","arguments":{"sql":"SELECT 1"}}}"#;
    let response = session.respond_to_line(next).await.expect("answered");
    assert_eq!(response["result"]["isError"], false, "{response}");
}

/// The server-side cancel has to stop the statement, not only drop the wait for it. Runs when
/// `variable` names a disposable server, for example `postgres://user:pass@localhost:5432/db`.
async fn assert_a_timed_out_statement_frees_the_connection(variable: &str, driver: DriverType, sleep: &str) {
    let Some(snippet) = std::env::var(variable)
        .ok()
        .and_then(|url| db_pro_core::domain::cloud_presets::parse_connection_snippet(&url).ok())
        .filter(|snippet| snippet.driver == driver)
    else {
        eprintln!("{variable} names no {driver:?} server; cancellation evidence was not collected");
        return;
    };
    let id = uuid::Uuid::new_v4();
    let app = DbProRuntime::new(std::env::temp_dir().join(format!("db-pro-mcp-server-{id}")))
        .await
        .expect("runtime initializes");
    let config = ConnectionConfig {
        name: "mcp-server".to_owned(),
        driver,
        host: snippet.host,
        port: snippet.port,
        database: snippet.database,
        username: snippet.username,
        ssl_mode: db_pro_core::domain::connection::SslMode::Disable,
        ..Default::default()
    };
    let password = snippet.password.unwrap_or_default();
    let created = app
        .connection_api()
        .create_detail(config, &password)
        .await
        .expect("created");
    let connection_id = created.id.to_string();
    app.connection_api().connect(&connection_id).await.expect("connects");
    let mut session = session(&app, &connection_id);
    session.driver = driver;
    session.timeout = Duration::from_millis(500);
    let call = |sql: &str| {
        serde_json::json!({"id": 1, "method": "tools/call",
            "params": {"name": "run_readonly_query", "arguments": {"sql": sql}}})
        .to_string()
    };

    let started = std::time::Instant::now();
    let response = session.respond_to_line(&call(sleep)).await.expect("answered");
    assert_eq!(response["result"]["content"][0]["text"], "query timed out after 500ms");

    session.timeout = Duration::from_secs(5);
    let response = session.respond_to_line(&call("SELECT 1")).await.expect("answered");
    assert_eq!(response["result"]["isError"], false, "{response}");
    assert!(
        started.elapsed() < Duration::from_secs(8),
        "the statement was not cancelled"
    );
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server in DATABASE_URL"]
async fn a_timed_out_postgres_statement_is_cancelled() {
    assert_a_timed_out_statement_frees_the_connection("DATABASE_URL", DriverType::Postgres, "SELECT pg_sleep(20)")
        .await;
}

#[tokio::test]
#[ignore = "requires a disposable MySQL server in MYSQL_URL"]
async fn a_timed_out_mysql_statement_is_cancelled() {
    assert_a_timed_out_statement_frees_the_connection("MYSQL_URL", DriverType::Mysql, "SELECT SLEEP(20)").await;
}
