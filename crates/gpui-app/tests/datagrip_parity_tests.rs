use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use db_pro_core::domain::connection::{ConnectionConfig, DriverType, SslMode, PRODUCT_MAX_ROWS};
use db_pro_core::domain::history::{Settings, SidebarTableNameFilter};
use db_pro_design_tokens::{
    DURATION_HOVER_SECS, DURATION_OVERLAY_SECS, DURATION_PRESS_SECS, DURATION_TAB_TRANSITION_SECS,
    DURATION_TOAST_DEFAULT_SECS, FONT_SIZE_BADGE, FONT_SIZE_BODY, FONT_SIZE_BODY_SM, FONT_SIZE_CAPTION,
    FONT_SIZE_DISPLAY, FONT_SIZE_SECTION_TITLE, FONT_SIZE_SUBHEADING, FONT_SIZE_UI_LABEL, RADIUS_BADGE_PILL,
    RADIUS_BUTTON, RADIUS_CARD, RADIUS_DIALOG, RADIUS_FULL, RADIUS_INPUT, SPACE_2XL, SPACE_3XL, SPACE_4XL, SPACE_5XL,
    SPACE_6XL, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XL, SPACE_XS, SPACE_XXS, STROKE_FOCUS, STROKE_THICK, STROKE_THIN,
};
use db_pro_protocol::{RequestId, UiCommand, UiConnectionDraft, UiDriver, UiSslMode};
use db_pro_runtime::{DbProRuntime, RuntimeCommand};
use db_pro_ui_adapter::{draft_to_domain, translate_command};

const SUPPORTED_LOCALES: [&str; 5] = ["en", "vi", "ja", "ko", "zh"];
const PARITY_LOCALE_KEYS: [&str; 10] = [
    "gpui.section_appearance_behavior",
    "gpui.section_database",
    "gpui.section_plugins",
    "gpui.section_data_sharing",
    "gpui.section_services",
    "gpui.palette_scope_database",
    "gpui.palette_scope_functions",
    "gpui.palette_scope_actions",
    "gpui.palette_scope_text",
    "gpui.settings_search_placeholder",
];
const GRID_STEP_PX: f32 = 4.0;
const MIN_CAPTURE_PNG_BYTES: usize = 1024;
const DEFAULT_CAPTURE_DELAY_MS: &str = "400";
const SAMPLE_PORT_PG: u16 = 5432;
const SAMPLE_FONT_SIZE: f32 = 13.5;
const SAMPLE_TAB_WIDTH: u8 = 4;
const SAMPLE_PAGE_SIZE: u32 = 250;

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let name = format!("db-pro-parity-{prefix}-{}", uuid::Uuid::new_v4());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).expect("create temp parity dir");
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

fn parse_locale_entries(path: &Path) -> BTreeMap<String, String> {
    let raw = std::fs::read_to_string(path).expect("read locale yml");
    let mut section = String::new();
    let mut entries = BTreeMap::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            section = trimmed.trim_end_matches(':').to_owned();
            continue;
        }
        let Some((key, val)) = trimmed.split_once(':') else {
            continue;
        };
        let full_key = format!("{section}.{}", key.trim());
        let value = val.trim().trim_matches('"').to_owned();
        assert!(!value.is_empty(), "empty value at {}:{}", path.display(), idx + 1);
        let prev = entries.insert(full_key.clone(), value);
        assert!(prev.is_none(), "duplicate key {full_key} in {}", path.display());
    }
    entries
}

fn sqlite_runtime_config(name: &str, db_path: &Path) -> ConnectionConfig {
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

#[cfg(target_os = "macos")]
fn is_macos_screen_locked() -> bool {
    const SWIFT_CHECK: &str = "import CoreGraphics\n\
        let dict = CGSessionCopyCurrentDictionary() as? [String: Any]\n\
        let locked = (dict?[\"CGSSessionScreenIsLocked\"] as? Int ?? 0) != 0\n\
        print(locked ? \"1\" : \"0\")";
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
fn design_tokens_scales_preserve_datagrip_parity_invariants() {
    let all_spaces = [
        SPACE_XXS, SPACE_XS, SPACE_SM, SPACE_MD, SPACE_LG, SPACE_XL, SPACE_2XL, SPACE_3XL, SPACE_4XL, SPACE_5XL,
        SPACE_6XL,
    ];
    assert!(std::hint::black_box(SPACE_XXS) > 0.0);
    assert!(all_spaces.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(all_spaces[1..].iter().all(|step| step % GRID_STEP_PX == 0.0));

    assert!(std::hint::black_box(RADIUS_BUTTON) <= RADIUS_INPUT);
    assert!(std::hint::black_box(RADIUS_INPUT) < RADIUS_CARD);
    assert!(std::hint::black_box(RADIUS_INPUT) < RADIUS_DIALOG);
    assert_eq!(std::hint::black_box(RADIUS_BADGE_PILL), RADIUS_FULL);

    let type_scale = [
        FONT_SIZE_DISPLAY,
        FONT_SIZE_SECTION_TITLE,
        FONT_SIZE_SUBHEADING,
        FONT_SIZE_BODY,
        FONT_SIZE_BODY_SM,
        FONT_SIZE_UI_LABEL,
        FONT_SIZE_CAPTION,
        FONT_SIZE_BADGE,
    ];
    assert!(type_scale.windows(2).all(|pair| pair[0] > pair[1]));
    assert!(std::hint::black_box(FONT_SIZE_BADGE) > 0.0);

    let strokes = [STROKE_THIN, STROKE_FOCUS, STROKE_THICK];
    assert!(strokes.windows(2).all(|pair| pair[0] < pair[1]));

    let strict_durations = [
        DURATION_PRESS_SECS,
        DURATION_HOVER_SECS,
        DURATION_OVERLAY_SECS,
        DURATION_TOAST_DEFAULT_SECS,
    ];
    assert!(strict_durations.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(std::hint::black_box(DURATION_OVERLAY_SECS) <= DURATION_TAB_TRANSITION_SECS);
    assert!(std::hint::black_box(DURATION_TAB_TRANSITION_SECS) < DURATION_TOAST_DEFAULT_SECS);
}

#[test]
fn locale_files_preserve_key_parity_and_datagrip_ui_keys() {
    let locales_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
    let baseline = parse_locale_entries(&locales_dir.join("en.yml"));
    let base_keys: BTreeSet<&str> = baseline.keys().map(String::as_str).collect();

    for key in PARITY_LOCALE_KEYS {
        assert!(base_keys.contains(key), "missing parity key {key} in en.yml");
    }

    for lang in SUPPORTED_LOCALES {
        let current = parse_locale_entries(&locales_dir.join(format!("{lang}.yml")));
        let cur_keys: BTreeSet<&str> = current.keys().map(String::as_str).collect();
        let missing: Vec<&str> = base_keys.difference(&cur_keys).copied().collect();
        let extra: Vec<&str> = cur_keys.difference(&base_keys).copied().collect();
        assert!(missing.is_empty(), "{lang}.yml missing keys: {missing:?}");
        assert!(extra.is_empty(), "{lang}.yml extra keys: {extra:?}");
    }
}

#[test]
fn ui_adapter_and_protocol_preserve_datagrip_parity_contracts() {
    let req = RequestId(42);
    let ddl_cmd = translate_command(UiCommand::LoadTableDdl {
        request_id: req,
        connection_id: "conn-1".to_owned(),
        schema: "public".to_owned(),
        table: "jobs".to_owned(),
    });
    assert!(matches!(
        ddl_cmd,
        Some(RuntimeCommand::LoadTableDdl { ref schema, ref table, .. })
            if schema == "public" && table == "jobs"
    ));

    for analyze_flag in [false, true] {
        let explain_cmd = translate_command(UiCommand::ExplainQuery {
            request_id: req,
            connection_id: "conn-1".to_owned(),
            sql: "SELECT 1".to_owned(),
            params: Vec::new(),
            analyze: analyze_flag,
            schema: Some("public".to_owned()),
            session_id: Some("tab-1".to_owned()),
        });
        assert!(matches!(
            explain_cmd,
            Some(RuntimeCommand::ExplainQuery { analyze, .. }) if analyze == analyze_flag
        ));
    }

    let pg_draft = UiConnectionDraft {
        name: "Xe Lạc Hồng".to_owned(),
        host: "localhost".to_owned(),
        port: "5432".to_owned(),
        database: "fullstack_starter".to_owned(),
        username: "postgres".to_owned(),
        password: "secret".to_owned(),
        driver: UiDriver::Postgres,
        ssl_mode: UiSslMode::VerifyCa,
        readonly: true,
        ..Default::default()
    };
    let (pg_cfg, pg_pass) = draft_to_domain(pg_draft).expect("valid postgres draft");
    assert_eq!(pg_cfg.port, SAMPLE_PORT_PG);
    assert_eq!(pg_cfg.ssl_mode, SslMode::VerifyCa);
    assert!(pg_cfg.readonly);
    assert_eq!(pg_pass, "secret");

    let bad_port = UiConnectionDraft {
        port: "not-a-port".to_owned(),
        ..Default::default()
    };
    assert!(draft_to_domain(bad_port).is_none());
}

#[test]
fn settings_schemas_filter_and_preferences_round_trip() {
    let mut settings = Settings {
        theme: "light".to_owned(),
        language: "vi".to_owned(),
        page_size: SAMPLE_PAGE_SIZE,
        editor_font_size: SAMPLE_FONT_SIZE,
        tab_width: SAMPLE_TAB_WIDTH,
        ..Default::default()
    };
    settings.sidebar_table_filters.insert(
        "conn-pg".to_owned(),
        SidebarTableNameFilter {
            include: vec!["jobs*".to_owned()],
            exclude: vec!["tmp_*".to_owned()],
        },
    );

    let encoded = serde_json::to_string(&settings).expect("serialize settings");
    let decoded: Settings = serde_json::from_str(&encoded).expect("deserialize settings");
    assert_eq!(decoded, settings);
}

#[tokio::test]
async fn runtime_sqlite_ddl_and_explain_modes_parity() {
    let temp = TempDirGuard::new("ddl-explain");
    let db_path = temp.path().join("parity.sqlite");
    let runtime = DbProRuntime::new(temp.path()).await.expect("init runtime");

    let created = runtime
        .connection_api()
        .create(sqlite_runtime_config("Parity SQLite", &db_path), "")
        .await
        .expect("create sqlite connection");
    runtime.connection_api().connect(&created.id).await.expect("connect");

    let setup = runtime
        .query_api()
        .execute_multi(
            &created.id,
            "CREATE TABLE jobs (id INTEGER PRIMARY KEY, title TEXT NOT NULL);
             INSERT INTO jobs (id, title) VALUES (1, 'Architect');",
            None,
            None,
        )
        .await
        .expect("create jobs table");
    assert!(setup.error.is_none(), "unexpected DDL error: {:?}", setup.error);

    let ddl = runtime
        .schema_api()
        .table_ddl(&created.id, "main", "jobs")
        .await
        .expect("load jobs table DDL")
        .sql;
    assert!(ddl.contains("CREATE TABLE") && ddl.contains("jobs"), "{ddl}");

    for analyze in [false, true] {
        let plan = runtime
            .query_api()
            .explain(&created.id, "SELECT id, title FROM jobs", &[], analyze, None)
            .await
            .expect("sqlite explain");
        assert!(!plan.is_null(), "explain plan (analyze={analyze}) should not be null");
    }

    let _ = runtime.connection_api().disconnect(&created.id).await;
}

#[test]
fn gpui_binary_welcome_capture_skips_sample_db_and_falls_back_cleanly() {
    let cases = [
        ("connections", "light", "1280x800"),
        ("unknown_parity_fallback", "dark", "1440x900"),
    ];

    for (state, theme, size) in cases {
        let temp = TempDirGuard::new(state);
        let data_dir = temp.path().join("data");
        let capture_png = temp.path().join("out.png");

        let output = Command::new(env!("CARGO_BIN_EXE_db-pro-gpui"))
            .env("DB_PRO_DATA_DIR", &data_dir)
            .env("DB_PRO_WINDOW_SIZE", size)
            .env("DB_PRO_GPUI_THEME", theme)
            .env("DB_PRO_CAPTURE_STATE", state)
            .env("DB_PRO_CAPTURE_TO", &capture_png)
            .env("DB_PRO_CAPTURE_DELAY_MS", DEFAULT_CAPTURE_DELAY_MS)
            .output()
            .expect("spawn db-pro-gpui binary");

        assert!(
            output.status.success(),
            "state={state} exited {:?}\nstderr: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            !data_dir.join("capture-sample.sqlite").exists(),
            "state={state} should not seed capture-sample.sqlite"
        );
        if cfg!(target_os = "macos") && !is_macos_screen_locked() {
            let png = std::fs::read(&capture_png).expect("read captured png");
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
            assert!(png.len() > MIN_CAPTURE_PNG_BYTES);
        }
    }
}
