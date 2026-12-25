use std::path::{Path, PathBuf};
use std::process::Command;

use db_pro_core::application::result_export::{
    export_result, format_result_sql_insert_qualified, ExportCell, ExportColumn, ExportFormat, ExportNullMode,
    ExportOptions, SqlInsertTarget,
};
use db_pro_core::domain::chart_engine::{
    ChartAggregation, ChartCell, ChartColumn, ChartConfig, ChartEngine, ChartKind,
};
use db_pro_core::domain::connection::{ConnectionConfig, DriverType, SslMode, PRODUCT_MAX_ROWS};
use db_pro_core::domain::history::Settings;
use db_pro_core::domain::query::{CellValue, QueryParam};
use db_pro_core::domain::sql_syntax::{
    scan_sql_diagnostics, tokenize_sql, SqlLintRuleConfig, SqlSyntaxDialect, SqlTokenKind,
};
use db_pro_protocol::{TaskBridge, UiCommand, UiEvent};
use db_pro_runtime::DbProRuntime;

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let path = std::env::temp_dir().join(format!("db-pro-gpui-smoke-{prefix}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).expect("create temp smoke dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn sqlite_config(name: &str, db_path: &Path) -> ConnectionConfig {
    ConnectionConfig {
        name: name.to_owned(),
        host: String::new(),
        port: 0,
        database: db_path.to_string_lossy().into_owned(),
        username: String::new(),
        driver: DriverType::SQLite,
        ssl_mode: SslMode::Disable,
        ssh_tunnel: None,
        ssh_profile_id: None,
        ssl_root_cert_path: None,
        ssl_client_cert_path: None,
        ssl_client_key_path: None,
        query_timeout_ms: 10_000,
        max_rows: PRODUCT_MAX_ROWS,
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

#[test]
fn wave1_settings_backward_compatible_deserialization() {
    let legacy_minimal_json = r#"{
        "theme": "dark",
        "language": "en",
        "default_connection_id": null,
        "page_size": 500
    }"#;
    let parsed: Settings = serde_json::from_str(legacy_minimal_json).expect("legacy settings JSON must deserialize");
    assert!(parsed.confirm_destructive_queries);
    assert!(parsed.restore_tabs_on_startup);
    assert_eq!(parsed.editor_font_size, 14.0);
    assert_eq!(parsed.tab_width, 2);
    assert!(!parsed.reduce_motion);
    assert!(parsed.keybindings.is_empty());

    let defaults = Settings::default();
    assert_eq!(parsed, defaults);

    // Empty `{}` lacks required pre-Wave-1 keys (`theme`, `language`, `default_connection_id`, `page_size`)
    // and fails cleanly instead of panicking.
    assert!(serde_json::from_str::<Settings>("{}").is_err());
}

#[test]
fn wave1_sql_syntax_tokenization_and_lint_diagnostics() {
    let pg_sql = "/* outer /* nested */ comment */ SELECT COUNT(id), tier::TEXT, $tag$hello 'pg'$tag$, 42 FROM customers WHERE note = NULL;";
    let pg_tokens = tokenize_sql(pg_sql, SqlSyntaxDialect::Postgres);
    assert_eq!(pg_tokens.first().map(|t| t.kind), Some(SqlTokenKind::Comment));

    let kinds: Vec<(SqlTokenKind, &str)> = pg_tokens
        .iter()
        .filter(|t| t.kind != SqlTokenKind::Whitespace)
        .map(|t| (t.kind, &pg_sql[t.range.0..t.range.1]))
        .collect();
    assert!(kinds.contains(&(SqlTokenKind::Keyword, "SELECT")));
    assert!(kinds.contains(&(SqlTokenKind::Function, "COUNT")));
    assert!(kinds.contains(&(SqlTokenKind::Type, "TEXT")));
    assert!(kinds.contains(&(SqlTokenKind::DollarQuote, "$tag$hello 'pg'$tag$")));
    assert!(kinds.contains(&(SqlTokenKind::Number, "42")));

    let sqlite_sql = "SELECT 'plain' FROM [my table] -- tail\n";
    let sqlite_tokens = tokenize_sql(sqlite_sql, SqlSyntaxDialect::SQLite);
    assert!(sqlite_tokens
        .iter()
        .any(|t| t.kind == SqlTokenKind::String && &sqlite_sql[t.range.0..t.range.1] == "'plain'"));
    assert!(sqlite_tokens
        .iter()
        .any(|t| t.kind == SqlTokenKind::Identifier && &sqlite_sql[t.range.0..t.range.1] == "[my table]"));
    assert!(sqlite_tokens
        .iter()
        .any(|t| t.kind == SqlTokenKind::Comment && &sqlite_sql[t.range.0..t.range.1] == "-- tail"));

    let lint_sql =
        "SELECT * , a AS dup, b AS dup FROM customers, orders WHERE x = NULL ORDER BY 1; DELETE FROM orders;";
    let diags = scan_sql_diagnostics(lint_sql, SqlSyntaxDialect::Postgres, &SqlLintRuleConfig::all_enabled());
    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
    for expected in [
        "lint.select-star",
        "lint.duplicate-alias",
        "lint.comma-join",
        "lint.null-compare",
        "lint.order-by-ordinal",
        "lint.delete-no-where",
    ] {
        assert!(codes.contains(&expected), "missing {expected} in {codes:?}");
    }
}

#[test]
fn wave1_chart_engine_kinds_aggregations_and_skip_accounting() {
    let columns = [
        ChartColumn {
            name: "category",
            data_type: "text",
        },
        ChartColumn {
            name: "value",
            data_type: "numeric",
        },
    ];
    let rows = vec![
        vec![ChartCell::Text("alpha"), ChartCell::Int(10)],
        vec![ChartCell::Text("alpha"), ChartCell::DecimalStr("20.0")],
        vec![ChartCell::Text("beta"), ChartCell::Float(6.0)],
        vec![ChartCell::Text("gamma"), ChartCell::Null],
        vec![ChartCell::Text("delta"), ChartCell::Text("not-a-number")],
    ];

    for (kind, agg, expected_alpha) in [
        (ChartKind::Bar, ChartAggregation::Count, 2.0),
        (ChartKind::Line, ChartAggregation::Sum, 30.0),
        (ChartKind::Area, ChartAggregation::Average, 15.0),
        (ChartKind::Scatter, ChartAggregation::Min, 10.0),
        (ChartKind::Bar, ChartAggregation::Max, 20.0),
    ] {
        let cfg = ChartConfig {
            chart_kind: kind,
            x_column: Some(0),
            y_column: Some(1),
            series_column: None,
            aggregation: agg,
            max_points: 1000,
        };
        let proj = ChartEngine::project(&columns, &rows, &cfg);
        assert_eq!(proj.skipped_null_y, 1);
        assert_eq!(proj.skipped_non_numeric_y, 1);
        assert_eq!(proj.total_skipped_y(), 2);
        let alpha = proj
            .points
            .iter()
            .find(|p| p.label == "alpha")
            .expect("alpha aggregated point");
        assert_eq!(alpha.y, expected_alpha);
    }

    // Pie 12-slice cap + "Other" rollup
    let pie_rows: Vec<Vec<ChartCell<'_>>> = (1..=15)
        .map(|idx| {
            let label = Box::leak(format!("slice-{idx:02}").into_boxed_str());
            vec![ChartCell::Text(label), ChartCell::Int(idx)]
        })
        .collect();
    let pie_cfg = ChartConfig {
        chart_kind: ChartKind::Pie,
        x_column: Some(0),
        y_column: Some(1),
        series_column: None,
        aggregation: ChartAggregation::Sum,
        max_points: 1000,
    };
    let pie_proj = ChartEngine::project(&columns, &pie_rows, &pie_cfg);
    assert_eq!(pie_proj.points.len(), 13);
    assert_eq!(pie_proj.points.last().map(|p| p.label.as_str()), Some("Other"));
    assert_eq!(pie_proj.points.last().map(|p| p.y), Some(1.0 + 2.0 + 3.0));
}

#[test]
fn wave1_result_export_formats_and_driver_quoting() {
    let columns = [
        ExportColumn {
            name: "id",
            data_type: "integer",
            nullable: false,
        },
        ExportColumn {
            name: "name",
            data_type: "text",
            nullable: true,
        },
        ExportColumn {
            name: "active",
            data_type: "boolean",
            nullable: true,
        },
    ];
    let rows = vec![
        vec![
            ExportCell::Number("1"),
            ExportCell::Text("O'Brien"),
            ExportCell::Bool(true),
        ],
        vec![ExportCell::Number("2"), ExportCell::Null, ExportCell::Bool(false)],
    ];

    let csv_bytes = export_result(
        &columns,
        &rows,
        &ExportOptions::new(ExportFormat::Csv, "users", "sqlite"),
    )
    .expect("csv export");
    let csv = String::from_utf8(csv_bytes).expect("utf8 csv");
    assert_eq!(csv, "id,name,active\n1,O'Brien,true\n2,\\N,false\n");

    let mut tsv_opts = ExportOptions::new(ExportFormat::Tsv, "users", "sqlite");
    tsv_opts.null_mode = ExportNullMode::EmptyString;
    let tsv = String::from_utf8(export_result(&columns, &rows, &tsv_opts).expect("tsv export")).expect("utf8 tsv");
    assert_eq!(tsv, "id\tname\tactive\n1\tO'Brien\ttrue\n2\t\tfalse\n");

    let json = String::from_utf8(
        export_result(
            &columns,
            &rows,
            &ExportOptions::new(ExportFormat::Json, "users", "postgres"),
        )
        .expect("json export"),
    )
    .expect("utf8 json");
    assert!(json.contains("\"name\": \"O'Brien\""), "{json}");
    assert!(json.contains("\"name\": null"), "{json}");

    let xlsx = export_result(
        &columns,
        &rows,
        &ExportOptions::new(ExportFormat::Excel, "users", "postgres"),
    )
    .expect("xlsx export");
    assert!(xlsx.starts_with(b"PK\x03\x04"));
    assert!(xlsx.len() > 200);

    let md = String::from_utf8(
        export_result(
            &columns,
            &rows,
            &ExportOptions::new(ExportFormat::Markdown, "users", "sqlite"),
        )
        .expect("markdown export"),
    )
    .expect("utf8 markdown");
    assert!(md.contains("| id | name | active |"), "{md}");
    assert!(md.contains("| 2 | NULL | false |"), "{md}");

    let pg_insert = String::from_utf8(
        export_result(
            &columns,
            &rows,
            &ExportOptions {
                format: ExportFormat::SqlInsert,
                null_mode: ExportNullMode::PostgresSentinel,
                table_name: "users",
                schema_name: Some("public"),
                driver: "postgres",
            },
        )
        .expect("pg insert export"),
    )
    .expect("utf8 sql");
    assert!(
        pg_insert.contains(
            "INSERT INTO \"public\".\"users\" (\"id\", \"name\", \"active\") VALUES\n  (1, 'O''Brien', TRUE),\n  (2, NULL, FALSE);"
        ),
        "{pg_insert}"
    );

    let mysql_insert = format_result_sql_insert_qualified(
        &columns,
        &rows,
        SqlInsertTarget {
            schema: "app",
            table: "users",
            driver: "mysql",
        },
    )
    .expect("sql export");
    assert!(
        mysql_insert.contains("INSERT INTO `app`.`users` (`id`, `name`, `active`)"),
        "{mysql_insert}"
    );
}

#[test]
fn protocol_task_bridge_round_trips_commands_and_events() {
    let (bridge, command_rx, event_tx) = TaskBridge::with_channels();
    let request_id = bridge.next_request_id();
    bridge
        .send(UiCommand::ListConnections { request_id })
        .expect("send command");
    assert!(matches!(
        command_rx.try_recv(),
        Ok(UiCommand::ListConnections { request_id: got }) if got == request_id
    ));

    event_tx
        .send(UiEvent::ConnectionsLoaded {
            request_id,
            connections: Vec::new(),
        })
        .expect("send UiEvent");
    let drained: Vec<_> = bridge.drain_events(16).collect();
    assert_eq!(drained.len(), 1);
    assert!(matches!(
        drained[0],
        UiEvent::ConnectionsLoaded { request_id: got, .. } if got == request_id
    ));
}

#[tokio::test]
async fn runtime_sqlite_end_to_end_smoke() {
    let temp = TempDirGuard::new("runtime");
    let db_path = temp.path().join("smoke.sqlite");

    let conn_id = {
        let runtime = DbProRuntime::new(temp.path()).await.expect("init runtime");
        let conn_api = runtime.connection_api();
        let created = conn_api
            .create(sqlite_config("Smoke SQLite", &db_path), "")
            .await
            .expect("create sqlite connection");
        conn_api.connect(&created.id).await.expect("connect sqlite");

        let query_api = runtime.query_api();
        let ddl = query_api
            .execute_multi(
                &created.id,
                "PRAGMA foreign_keys = ON;
                 CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
                 CREATE TABLE orders (
                     id INTEGER PRIMARY KEY,
                     customer_id INTEGER NOT NULL REFERENCES customers(id),
                     total_cents INTEGER NOT NULL
                 );
                 INSERT INTO customers (id, name) VALUES (1, 'Ada'), (2, 'Grace');
                 INSERT INTO orders (id, customer_id, total_cents) VALUES (10, 1, 4500), (11, 2, 7200);",
                None,
                None,
            )
            .await
            .expect("seed schema and rows");
        assert!(ddl.error.is_none(), "unexpected DDL error: {:?}", ddl.error);

        let schema = runtime
            .schema_api()
            .introspect_summary(&created.id, true)
            .await
            .expect("introspect sqlite schema");
        assert!(schema.tables.iter().any(|t| t == "customers"), "{:?}", schema.tables);
        assert!(schema.tables.iter().any(|t| t == "orders"), "{:?}", schema.tables);
        let orders_summary = schema
            .table_details
            .iter()
            .find(|t| t.name == "orders")
            .expect("orders table summary");
        assert!(
            orders_summary
                .foreign_keys
                .iter()
                .any(|fk| fk.to_table == "customers" && fk.from_columns == ["customer_id"]),
            "missing FK to customers: {:?}",
            orders_summary.foreign_keys
        );

        let result = query_api
            .execute_with_params(
                &created.id,
                "SELECT c.name, o.total_cents FROM orders o JOIN customers c ON c.id = o.customer_id WHERE c.name = $1",
                &[QueryParam::Text("Ada".into())],
                None,
                None,
            )
            .await
            .expect("parameterized query");
        assert_eq!(result.rows.len(), 1);
        assert_eq!(result.rows[0].0[0], CellValue::Text("Ada".into()));
        assert_eq!(result.rows[0].0[1], CellValue::Int64(4500));

        let plan = query_api
            .explain(
                &created.id,
                "SELECT * FROM orders WHERE customer_id = 1",
                &[],
                false,
                None,
            )
            .await
            .expect("sqlite EXPLAIN QUERY PLAN");
        assert!(!plan.is_null(), "explain plan must not be null");

        conn_api.disconnect(&created.id).await.expect("disconnect sqlite");
        created.id
    };

    // Re-open runtime against same data dir and verify connection metadata persisted cleanly.
    let reopened = DbProRuntime::new(temp.path()).await.expect("reopen runtime");
    let listed = reopened
        .connection_api()
        .list()
        .await
        .expect("list persisted connections");
    assert!(
        listed.iter().any(|c| c.id == conn_id && c.name == "Smoke SQLite"),
        "persisted connection missing after reopen: {listed:?}"
    );
}

#[cfg(target_os = "macos")]
fn is_macos_screen_locked() -> bool {
    const SWIFT_CHECK: &str = r#"
import CoreGraphics
let dict = CGSessionCopyCurrentDictionary() as? [String: Any]
let locked = (dict?["CGSSessionScreenIsLocked"] as? Int ?? 0) != 0
print(locked ? "1" : "0")
"#;
    Command::new("/usr/bin/swift")
        .arg("-e")
        .arg(SWIFT_CHECK)
        .output()
        .ok()
        .is_some_and(|out| String::from_utf8_lossy(&out.stdout).trim() == "1")
}

#[cfg(not(target_os = "macos"))]
fn is_macos_screen_locked() -> bool {
    false
}

#[test]
fn gpui_binary_capture_query_smoke() {
    let temp = TempDirGuard::new("bin");
    let data_dir = temp.path().join("data");
    let capture_png = temp.path().join("out.png");

    let output = Command::new(env!("CARGO_BIN_EXE_db-pro-gpui"))
        .env("DB_PRO_DATA_DIR", &data_dir)
        .env("DB_PRO_WINDOW_SIZE", "1280x800")
        .env("DB_PRO_GPUI_THEME", "dark")
        .env("DB_PRO_CAPTURE_STATE", "query")
        .env("DB_PRO_CAPTURE_TO", &capture_png)
        .env("DB_PRO_CAPTURE_DELAY_MS", "500")
        .output()
        .expect("spawn db-pro-gpui binary");

    assert!(
        output.status.success(),
        "db-pro-gpui exited with {:?}\nstdout: {}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let seeded_db = data_dir.join("capture-sample.sqlite");
    assert!(
        seeded_db.is_file(),
        "expected seeded SQLite DB at {}",
        seeded_db.display()
    );
    let db_meta = std::fs::metadata(&seeded_db).expect("stat seeded DB");
    assert!(db_meta.len() > 0, "seeded DB must be non-empty");

    if cfg!(target_os = "macos") && !is_macos_screen_locked() {
        let png_bytes = std::fs::read(&capture_png).expect("capture PNG must exist when screen is unlocked");
        assert!(
            png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            "captured file is not a valid PNG"
        );
        assert!(png_bytes.len() > 1024, "captured PNG unexpectedly tiny");
    }
}
