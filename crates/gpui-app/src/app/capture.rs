//! Deterministic macOS capture and state-seeding harness (`DB_PRO_CAPTURE_TO`).
//!
//! Inert when `DB_PRO_CAPTURE_TO` is unset or empty so normal launches carry zero overhead.

use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::Command;
use std::time::Duration;

use db_pro_core::domain::connection::{ConnectionConfig, DriverType, SslMode, PRODUCT_MAX_ROWS};
use db_pro_protocol::{UiConnectionSummary, UiDriver, UiSslMode};
use db_pro_runtime::DbProRuntime;
use gpui_kit::{AnyWindowHandle, Context, Task, Window};

use super::command_palette::{PaletteMode, QuickOpenScope};
use super::workspace_section::WorkspaceSection;
use super::MigrationShell;
use crate::mongodb_workbench::MongoCaptureState;

const CAPTURE_TO_ENV: &str = "DB_PRO_CAPTURE_TO";
const CAPTURE_STATE_ENV: &str = "DB_PRO_CAPTURE_STATE";
const CAPTURE_DELAY_ENV: &str = "DB_PRO_CAPTURE_DELAY_MS";
/// Name of a saved connection to capture instead of the seeded sample database.
const CAPTURE_CONNECTION_ENV: &str = "DB_PRO_CAPTURE_CONNECTION";
const LEGACY_CONNECTION_FORM_ENV: &str = "DB_PRO_GPUI_CAPTURE_CONNECTION_FORM";

const DEFAULT_DELAY_MS: u64 = 900;
const MIN_DELAY_MS: u64 = 100;
const MAX_DELAY_MS: u64 = 30_000;
const WATCHDOG_EXTRA_MS: u64 = 15_000;

pub(crate) const CAPTURE_SAMPLE_QUERY_SQL: &str = "\
SELECT c.name, COUNT(o.id) AS orders, SUM(o.total_cents)/100.0 AS revenue \
FROM customers c \
JOIN orders o ON o.customer_id = c.id \
GROUP BY c.id \
ORDER BY revenue DESC";

const CAPTURE_SAMPLE_SEED_SQL: &str = "\
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS customers (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    email TEXT NOT NULL UNIQUE,
    tier TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS orders (
    id INTEGER PRIMARY KEY,
    customer_id INTEGER NOT NULL REFERENCES customers(id),
    status TEXT NOT NULL,
    total_cents INTEGER NOT NULL,
    ordered_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS order_items (
    id INTEGER PRIMARY KEY,
    order_id INTEGER NOT NULL REFERENCES orders(id),
    sku TEXT NOT NULL,
    product_name TEXT NOT NULL,
    quantity INTEGER NOT NULL,
    unit_price_cents INTEGER NOT NULL
);
INSERT OR IGNORE INTO customers (id, name, email, tier, created_at) VALUES
    (1, 'Ada Lovelace', 'ada@analytical.org', 'Enterprise', '2026-01-12'),
    (2, 'Grace Hopper', 'grace@compiler.io', 'Enterprise', '2026-01-18'),
    (3, 'Margaret Hamilton', 'margaret@apollo.dev', 'Pro', '2026-02-04'),
    (4, 'Barbara Liskov', 'barbara@clutype.edu', 'Pro', '2026-02-19'),
    (5, 'Alan Turing', 'alan@bletchley.uk', 'Starter', '2026-03-01'),
    (6, 'Edsger Dijkstra', 'edsger@shortest.nl', 'Starter', '2026-03-09');
INSERT OR IGNORE INTO orders (id, customer_id, status, total_cents, ordered_at) VALUES
    (101, 1, 'paid', 48900, '2026-04-01'),
    (102, 1, 'paid', 31200, '2026-04-14'),
    (103, 2, 'paid', 62500, '2026-04-03'),
    (104, 2, 'shipped', 28400, '2026-04-19'),
    (105, 3, 'paid', 41500, '2026-04-06'),
    (106, 3, 'pending', 19800, '2026-04-21'),
    (107, 4, 'paid', 36900, '2026-04-08'),
    (108, 4, 'paid', 15400, '2026-04-22'),
    (109, 5, 'paid', 22800, '2026-04-11'),
    (110, 6, 'shipped', 17500, '2026-04-15');
INSERT OR IGNORE INTO order_items (id, order_id, sku, product_name, quantity, unit_price_cents) VALUES
    (1001, 101, 'DBX-ENT', 'DB Pro Enterprise Seat', 2, 24450),
    (1002, 102, 'SQL-OPT', 'Query Optimizer Pack', 1, 31200),
    (1003, 103, 'DBX-ENT', 'DB Pro Enterprise Seat', 2, 24450),
    (1004, 103, 'ER-MOD', 'Schema Modeling Suite', 1, 13600),
    (1005, 104, 'MIG-PRO', 'Migration Runner Pro', 2, 14200),
    (1006, 105, 'DBX-PRO', 'DB Pro Team Seat', 3, 13833),
    (1007, 106, 'ER-MOD', 'Schema Modeling Suite', 1, 19800),
    (1008, 107, 'SQL-OPT', 'Query Optimizer Pack', 1, 36900),
    (1009, 108, 'AUD-LOG', 'Audit Retention Addon', 2, 7700),
    (1010, 109, 'DBX-STD', 'DB Pro Solo Seat', 2, 11400),
    (1011, 110, 'DBX-STD', 'DB Pro Solo Seat', 1, 17500);";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaptureState {
    /// A workspace section that needs no setup of its own.
    Section(WorkspaceSection),
    Connections,
    WelcomePlugins,
    ConnectionEditor,
    Query,
    Notifications,
    NotificationsEmpty,
    NotificationsErrors,
    QuerySidebarExpanded,
    QuerySidebarEmpty,
    QueryChart,
    Files,
    Services,
    Agent,
    AgentPatchDraft,
    SchemaCompare,
    TablePreview,
    TableDdl,
    TableTabs,
    TableTabsSwitch,
    ErDiagram,
    ErDiagramInspector,
    ErDiagramEntities,
    SavedTasks,
    Settings,
    SettingsPlugins,
    Palette,
    PaletteActions,
    TablePreviewEditing,
    TablePreviewRecord,
    MongoDb,
    MongoDbLoading,
    MongoDbError,
    MongoDbEmpty,
    QueryTransactionFailed,
    QueryConnectionLost,
    QueryNewSession,
    QueryIdleDisconnected,
    QueryRollbackReview,
    QueryBuilder,
}

impl CaptureState {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "connections" => Some(Self::Connections),
            "welcome_plugins" | "welcome-plugins" => Some(Self::WelcomePlugins),
            "connection_editor" | "connection-editor" => Some(Self::ConnectionEditor),
            "query" => Some(Self::Query),
            "notifications" => Some(Self::Notifications),
            "notifications_empty" | "notifications-empty" => Some(Self::NotificationsEmpty),
            "notifications_errors" | "notifications-errors" => Some(Self::NotificationsErrors),
            "query_sidebar_expanded" | "query-sidebar-expanded" => Some(Self::QuerySidebarExpanded),
            "query_sidebar_empty" | "query-sidebar-empty" => Some(Self::QuerySidebarEmpty),
            "query_chart" | "query-chart" => Some(Self::QueryChart),
            "files" => Some(Self::Files),
            "services" => Some(Self::Services),
            "agent" => Some(Self::Agent),
            "agent_patch_draft" | "agent-patch-draft" => Some(Self::AgentPatchDraft),
            "schema_compare" | "schema-compare" => Some(Self::SchemaCompare),
            "table_preview" | "table-preview" => Some(Self::TablePreview),
            "table_ddl" | "table-ddl" => Some(Self::TableDdl),
            "table_preview_editing" | "table-preview-editing" => Some(Self::TablePreviewEditing),
            "table_preview_record" | "table-preview-record" => Some(Self::TablePreviewRecord),
            "table_tabs" | "table-tabs" => Some(Self::TableTabs),
            "table_tabs_switch" | "table-tabs-switch" => Some(Self::TableTabsSwitch),
            "mongodb" => Some(Self::MongoDb),
            "mongodb_loading" | "mongodb-loading" => Some(Self::MongoDbLoading),
            "mongodb_error" | "mongodb-error" => Some(Self::MongoDbError),
            "mongodb_empty" | "mongodb-empty" => Some(Self::MongoDbEmpty),
            "query_transaction_failed" | "query-transaction-failed" => Some(Self::QueryTransactionFailed),
            "query_connection_lost" | "query-connection-lost" => Some(Self::QueryConnectionLost),
            "query_new_session" | "query-new-session" => Some(Self::QueryNewSession),
            "query_idle_disconnected" | "query-idle-disconnected" => Some(Self::QueryIdleDisconnected),
            "query_rollback_review" | "query-rollback-review" => Some(Self::QueryRollbackReview),
            "er_diagram" | "er-diagram" => Some(Self::ErDiagram),
            "er_diagram_inspector" | "er-diagram-inspector" => Some(Self::ErDiagramInspector),
            "er_diagram_entities" | "er-diagram-entities" => Some(Self::ErDiagramEntities),
            "saved_tasks" | "saved-tasks" | "tasks" => Some(Self::SavedTasks),
            "settings" => Some(Self::Settings),
            "security" => Some(Self::Section(WorkspaceSection::Security)),
            "server" => Some(Self::Section(WorkspaceSection::Server)),
            "objects" => Some(Self::Section(WorkspaceSection::Objects)),
            "settings_plugins" | "settings-plugins" => Some(Self::SettingsPlugins),
            "palette" | "command_palette" | "quick_open" => Some(Self::Palette),
            "palette_actions" | "palette-actions" => Some(Self::PaletteActions),
            "query_builder" | "query-builder" | "visual_query_builder" | "visual-query-builder" => {
                Some(Self::QueryBuilder)
            }
            _ => None,
        }
    }

    pub(crate) fn needs_sample_database(self) -> bool {
        !matches!(
            self,
            Self::Connections
                | Self::WelcomePlugins
                | Self::ConnectionEditor
                | Self::MongoDb
                | Self::MongoDbLoading
                | Self::MongoDbError
                | Self::MongoDbEmpty
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CaptureConfig {
    pub(crate) output_path: PathBuf,
    pub(crate) state: CaptureState,
    pub(crate) delay_ms: u64,
    pub(crate) connection_name: Option<String>,
}

impl CaptureConfig {
    pub(crate) fn from_env() -> Option<Self> {
        let output = std::env::var_os(CAPTURE_TO_ENV).filter(|value| !value.is_empty())?;
        let state = resolve_capture_state(
            std::env::var(CAPTURE_STATE_ENV).ok().as_deref(),
            std::env::var_os(LEGACY_CONNECTION_FORM_ENV).is_some_and(|v| !v.is_empty()),
        );
        let delay_ms = parse_delay_ms(std::env::var(CAPTURE_DELAY_ENV).ok().as_deref());
        Some(Self {
            output_path: PathBuf::from(output),
            state,
            delay_ms,
            connection_name: std::env::var(CAPTURE_CONNECTION_ENV)
                .ok()
                .map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty()),
        })
    }
}

fn resolve_capture_state(raw_state: Option<&str>, legacy_connection_form: bool) -> CaptureState {
    if let Some(parsed) = raw_state.and_then(CaptureState::parse) {
        return parsed;
    }
    if legacy_connection_form {
        CaptureState::ConnectionEditor
    } else {
        CaptureState::Connections
    }
}

fn parse_delay_ms(raw: Option<&str>) -> u64 {
    raw.and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|&ms| ms > 0)
        .map_or(DEFAULT_DELAY_MS, |ms| ms.clamp(MIN_DELAY_MS, MAX_DELAY_MS))
}

fn quote_sql_identifier(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
}

fn build_named_connection_sample_sql(table_pair: Option<(String, String)>) -> String {
    match table_pair {
        Some((schema, table)) => format!(
            "SELECT * FROM {}.{} LIMIT 25",
            quote_sql_identifier(&schema),
            quote_sql_identifier(&table)
        ),
        None => concat!(
            "SELECT table_schema, table_name, table_type ",
            "FROM information_schema.tables ",
            "WHERE table_schema = 'public' ",
            "ORDER BY table_name LIMIT 25"
        )
        .to_owned(),
    }
}

fn choose_capture_table_pair(
    is_named: bool,
    primary: Option<(String, String)>,
    requested: Option<(String, String)>,
    fallback: (&str, &str),
) -> (String, String) {
    if is_named {
        if let Some(pair) = requested.or(primary) {
            return pair;
        }
    }
    (fallback.0.to_owned(), fallback.1.to_owned())
}

fn resolve_table_pair(
    workbench: &crate::query_workbench::QueryWorkbench,
    is_named: bool,
    index: usize,
    fallback: (&str, &str),
) -> (String, String) {
    if !is_named {
        return (fallback.0.to_owned(), fallback.1.to_owned());
    }
    let primary = workbench.query_summary_table_pair(0);
    let requested = if index == 0 {
        primary.clone()
    } else {
        workbench.query_summary_table_pair(index)
    };
    choose_capture_table_pair(true, primary, requested, fallback)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CapturePhase {
    Init,
    WaitWorkspace,
    WaitSchema,
    WaitQueryResult,
    WaitTablePreview,
    Settling,
    Done,
}

pub(crate) struct CaptureController {
    config: CaptureConfig,
    sample_connection_id: Option<String>,
    window_handle: Option<AnyWindowHandle>,
    phase: CapturePhase,
    timer_task: Option<Task<()>>,
    watchdog_task: Option<Task<()>>,
}

impl CaptureController {
    pub(crate) fn new(
        config: CaptureConfig,
        sample_connection_id: Option<String>,
        window_handle: AnyWindowHandle,
    ) -> Self {
        Self {
            config,
            sample_connection_id,
            window_handle: Some(window_handle),
            phase: CapturePhase::Init,
            timer_task: None,
            watchdog_task: None,
        }
    }
}

pub(crate) async fn ensure_capture_sample_db(runtime: &DbProRuntime) -> Result<String, String> {
    let sample_path = runtime.data_dir().join("capture-sample.sqlite");
    let sample_path_str = sample_path.to_string_lossy().into_owned();
    let api = runtime.connection_api();
    let existing = api.list().await.map_err(|err| err.message)?;
    let connection_id = if let Some(found) = existing
        .iter()
        .find(|conn| conn.driver.eq_ignore_ascii_case("sqlite") && conn.database == sample_path_str)
    {
        found.id.clone()
    } else {
        let created = api
            .create(sample_sqlite_config(sample_path_str), "")
            .await
            .map_err(|err| err.message)?;
        created.id
    };

    api.connect(&connection_id).await.map_err(|err| err.message)?;
    let seed_result = runtime
        .query_api()
        .execute_multi(&connection_id, CAPTURE_SAMPLE_SEED_SQL, None, None)
        .await;
    let _ = api.disconnect(&connection_id).await;
    let result = seed_result.map_err(|err| err.message)?;
    if let Some((idx, err)) = result.error {
        return Err(format!("capture sample seed statement {idx} failed: {}", err.message));
    }
    Ok(connection_id)
}

fn sample_sqlite_config(database_path: String) -> ConnectionConfig {
    ConnectionConfig {
        name: "Capture Sample (SQLite)".to_owned(),
        host: String::new(),
        port: 0,
        database: database_path,
        username: String::new(),
        driver: DriverType::SQLite,
        ssl_mode: SslMode::Disable,
        ssh_tunnel: None,
        ssh_profile_id: None,
        ssl_root_cert_path: None,
        ssl_client_cert_path: None,
        ssl_client_key_path: None,
        query_timeout_ms: 30_000,
        max_rows: PRODUCT_MAX_ROWS,
        color: Some("#10a37f".to_owned()),
        tags: vec!["capture".to_owned(), "sample".to_owned()],
        group: Some("Samples".to_owned()),
        favorite: false,
        environment: Default::default(),
        readonly: false,
        create_if_missing: true,
        mongo: None,
    }
}

impl MigrationShell {
    pub(super) fn capture_window_handle(&self) -> Option<AnyWindowHandle> {
        self.capture.as_ref().and_then(|c| c.window_handle)
    }

    fn has_named_capture_connection(&self) -> bool {
        self.capture
            .as_ref()
            .is_some_and(|c| c.config.connection_name.is_some())
    }

    pub(super) fn drive_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((state, phase, sample_id)) = self
            .capture
            .as_ref()
            .map(|c| (c.config.state, c.phase, c.sample_connection_id.clone()))
        else {
            return;
        };
        if matches!(phase, CapturePhase::Settling | CapturePhase::Done) {
            return;
        }
        self.ensure_capture_watchdog(cx);

        match state {
            CaptureState::Connections => {
                if self.connections.is_some() {
                    self.start_capture_settle(cx);
                }
            }
            CaptureState::WelcomePlugins => {
                if self.connections.is_some() {
                    self.welcome_modal = Some(super::islands_modals::WelcomeModal::Plugins);
                    self.start_capture_settle(cx);
                }
            }
            CaptureState::ConnectionEditor => self.step_connection_editor_capture(window, cx),
            CaptureState::MongoDb
            | CaptureState::MongoDbLoading
            | CaptureState::MongoDbError
            | CaptureState::MongoDbEmpty => {
                self.step_mongodb_capture(state, window, cx);
            }
            _ => self.step_database_capture(state, phase, sample_id.as_deref(), window, cx),
        }
    }

    fn step_connection_editor_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.is_none() {
            self.open_new_connection(window, cx);
            if std::env::var_os("DB_PRO_GPUI_CAPTURE_MONGODB_CONNECTION").is_some() {
                if let Some(editor) = &mut self.editor {
                    editor.switch_driver(UiDriver::MongoDb, window, cx);
                }
            }
        }
        self.start_capture_settle(cx);
    }

    fn step_query_builder_capture(&mut self, cx: &mut Context<Self>) {
        self.show_section(WorkspaceSection::Builder, cx);
        if let Some(builder) = self.active_workspace().map(|workspace| workspace.builder.clone()) {
            builder.update(cx, |panel, cx| panel.seed_capture(cx));
        }
        self.start_capture_settle(cx);
    }

    fn step_mongodb_capture(&mut self, state: CaptureState, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_workspace().is_none() {
            self.add_workspace(
                UiConnectionSummary {
                    id: "capture-mongodb".into(),
                    name: "MongoDB sample".into(),
                    host: String::new(),
                    port: 0,
                    database: "app".into(),
                    username: String::new(),
                    driver: "MongoDB".into(),
                    ssl_mode: UiSslMode::Disable,
                    readonly: false,
                    create_if_missing: false,
                    mongo_uri: Some("mongodb://localhost:27017/".into()),
                    tags: vec![],
                    group: None,
                    favorite: false,
                    environment: Default::default(),
                },
                window,
                cx,
            );
        }
        if let Some(panel) = self.active_workspace().and_then(|workspace| workspace.mongodb.clone()) {
            let capture_state = match state {
                CaptureState::MongoDb => MongoCaptureState::Normal,
                CaptureState::MongoDbLoading => MongoCaptureState::Loading,
                CaptureState::MongoDbError => MongoCaptureState::Error,
                CaptureState::MongoDbEmpty => MongoCaptureState::Empty,
                _ => return,
            };
            panel.update(cx, |panel, cx| panel.seed_capture(capture_state, cx));
            self.start_capture_settle(cx);
        }
    }

    fn ensure_capture_watchdog(&mut self, cx: &mut Context<Self>) {
        let Some(capture) = &mut self.capture else {
            return;
        };
        if capture.watchdog_task.is_some() {
            return;
        }
        let timeout_ms = capture.config.delay_ms.saturating_add(WATCHDOG_EXTRA_MS);
        let output_path = capture.config.output_path.clone();
        capture.watchdog_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(timeout_ms)).await;
            let should_capture = this
                .update(cx, |shell, _| {
                    shell
                        .capture
                        .as_ref()
                        .is_some_and(|c| !matches!(c.phase, CapturePhase::Settling | CapturePhase::Done))
                })
                .unwrap_or(false);
            if !should_capture {
                return;
            }
            tracing::warn!("capture watchdog elapsed; capturing current window state");
            run_capture_and_quit(&this, output_path, cx).await;
        }));
    }

    fn step_database_capture(
        &mut self,
        state: CaptureState,
        phase: CapturePhase,
        sample_id: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match phase {
            CapturePhase::Init => self.begin_capture_connection(sample_id, cx),
            CapturePhase::WaitWorkspace => {
                if self.active_workspace().is_some() {
                    self.set_capture_phase(CapturePhase::WaitSchema);
                    self.step_capture_schema(state, window, cx);
                }
            }
            CapturePhase::WaitSchema => self.step_capture_schema(state, window, cx),
            CapturePhase::WaitQueryResult => self.step_capture_query_result(state, window, cx),
            CapturePhase::WaitTablePreview => self.step_wait_table_preview(state, window, cx),
            CapturePhase::Settling | CapturePhase::Done => {}
        }
    }

    fn step_wait_table_preview(&mut self, state: CaptureState, window: &mut Window, cx: &mut Context<Self>) {
        let Some(query) = self.active_workspace().map(|ws| ws.query.clone()) else {
            return;
        };
        if !query.read(cx).has_table_preview_data() {
            return;
        }
        let is_named = self.has_named_capture_connection();
        let (first_schema, first_table) = resolve_table_pair(query.read(cx), is_named, 0, ("main", "orders"));
        // The switch state proves a table that loaded in the background shows its rows.
        if state == CaptureState::TableTabsSwitch
            && query.update(cx, |workbench, cx| {
                workbench.capture_activate_table((&first_schema, &first_table), cx)
            })
        {
            return;
        }
        if state != CaptureState::TableDdl {
            query.update(cx, |workbench, cx| {
                workbench.set_capture_table_preview_state(
                    state == CaptureState::TablePreviewEditing,
                    state == CaptureState::TablePreviewRecord,
                    window,
                    cx,
                );
            });
        }
        self.start_capture_settle(cx);
    }

    fn begin_capture_connection(&mut self, sample_id: Option<&str>, cx: &mut Context<Self>) {
        if !self.workspaces.is_empty() {
            self.set_capture_phase(CapturePhase::WaitSchema);
            return;
        }
        let Some(connections) = self.connections.as_ref() else {
            return;
        };
        let named = self.capture.as_ref().and_then(|c| c.config.connection_name.clone());
        if let Some(name) = &named {
            let Some(connection) = connections
                .iter()
                .find(|conn| conn.name.eq_ignore_ascii_case(name))
                .cloned()
            else {
                tracing::warn!(%name, "capture connection not found; capturing the connection list");
                self.start_capture_settle(cx);
                return;
            };
            if self.pending_connect.is_none() {
                self.open_connection(connection, cx);
            }
            self.set_capture_phase(CapturePhase::WaitWorkspace);
            return;
        }
        let target = sample_id
            .and_then(|id| connections.iter().find(|conn| conn.id == id))
            .or_else(|| {
                connections
                    .iter()
                    .find(|conn| conn.driver.eq_ignore_ascii_case("sqlite"))
            })
            .or_else(|| connections.first())
            .cloned();
        let Some(connection) = target else {
            tracing::warn!("capture requested a database view but no connections exist");
            self.start_capture_settle(cx);
            return;
        };
        if self.pending_connect.is_none() {
            self.open_connection(connection, cx);
        }
        self.set_capture_phase(CapturePhase::WaitWorkspace);
    }

    fn step_capture_schema(&mut self, state: CaptureState, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = self.active_workspace() else {
            return;
        };
        if !ws.query.read(cx).has_schema_summary() {
            return;
        }
        let query = ws.query.clone();
        let sample_sql = if self.has_named_capture_connection() {
            let pair = query.read(cx).query_summary_table_pair(0);
            build_named_connection_sample_sql(pair)
        } else {
            CAPTURE_SAMPLE_QUERY_SQL.to_owned()
        };
        let show_chart = state == CaptureState::QueryChart;
        query.update(cx, |workbench, cx| {
            workbench.set_capture_chart_visible(show_chart);
            workbench.run_capture_sql(&sample_sql, window, cx);
        });
        self.set_capture_phase(CapturePhase::WaitQueryResult);
    }

    fn step_capture_query_result(&mut self, state: CaptureState, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = self.active_workspace() else {
            return;
        };
        let query = ws.query.clone();
        let finished = {
            let reader = query.read(cx);
            !reader.is_running_query() && reader.has_query_output()
        };
        if !finished {
            return;
        }
        let is_named = self.has_named_capture_connection();
        match state {
            CaptureState::Query | CaptureState::QueryChart => self.start_capture_settle(cx),
            CaptureState::QueryTransactionFailed
            | CaptureState::QueryConnectionLost
            | CaptureState::QueryNewSession
            | CaptureState::QueryIdleDisconnected
            | CaptureState::QueryRollbackReview => {
                query.update(cx, |workbench, _cx| match state {
                    CaptureState::QueryTransactionFailed => workbench.seed_capture_failed_transaction(),
                    CaptureState::QueryConnectionLost => workbench.seed_capture_lost_session(false),
                    CaptureState::QueryNewSession => workbench.seed_capture_lost_session(true),
                    CaptureState::QueryIdleDisconnected => workbench.note_idle_disconnect(15),
                    _ => workbench.seed_capture_rollback_review(),
                });
                self.start_capture_settle(cx);
            }
            CaptureState::Notifications | CaptureState::NotificationsEmpty | CaptureState::NotificationsErrors => {
                self.apply_notifications_capture(state, cx);
            }
            CaptureState::QuerySidebarExpanded | CaptureState::QuerySidebarEmpty => {
                self.apply_sidebar_capture(state, &query, is_named, window, cx);
            }
            CaptureState::TablePreview
            | CaptureState::TablePreviewEditing
            | CaptureState::TablePreviewRecord
            | CaptureState::TableDdl
            | CaptureState::TableTabs
            | CaptureState::TableTabsSwitch
            | CaptureState::ErDiagram
            | CaptureState::ErDiagramInspector
            | CaptureState::ErDiagramEntities => {
                self.apply_table_or_diagram_capture(state, &query, is_named, window, cx);
            }
            _ => self.apply_shell_section_capture(state, window, cx),
        }
    }

    fn apply_shell_section_capture(&mut self, state: CaptureState, window: &mut Window, cx: &mut Context<Self>) {
        match state {
            CaptureState::Files => self.workspace_files_open = true,
            CaptureState::Services => self.services_open = true,
            CaptureState::Agent => self.show_section(WorkspaceSection::Agent, cx),
            CaptureState::AgentPatchDraft => {
                self.show_section(WorkspaceSection::Agent, cx);
                if let Some(ws) = self.active_workspace() {
                    let agent = ws.agent.clone();
                    agent.update(cx, |agent, cx| agent.seed_capture_patch_draft(window, cx));
                }
            }
            CaptureState::SchemaCompare => self.show_section(WorkspaceSection::Compare, cx),
            CaptureState::QueryBuilder => self.step_query_builder_capture(cx),
            CaptureState::SavedTasks => self.show_section(WorkspaceSection::Tasks, cx),
            CaptureState::Settings => self.show_section(WorkspaceSection::Settings, cx),
            CaptureState::Section(section) => self.show_section(section, cx),
            CaptureState::SettingsPlugins => self.open_settings_section("plugins", true, cx),
            CaptureState::Palette | CaptureState::PaletteActions => {
                let scope = if state == CaptureState::PaletteActions {
                    QuickOpenScope::Actions
                } else {
                    QuickOpenScope::All
                };
                self.open_palette_mode(PaletteMode::QuickOpen { scope }, window, cx);
            }
            _ => return,
        }
        self.start_capture_settle(cx);
    }

    fn apply_notifications_capture(&mut self, state: CaptureState, cx: &mut Context<Self>) {
        self.feedback.seed_capture_popover();
        if state == CaptureState::NotificationsEmpty {
            self.feedback.clear();
        }
        if state == CaptureState::NotificationsErrors {
            self.feedback.errors_only = true;
        }
        self.start_capture_settle(cx);
    }

    fn apply_sidebar_capture(
        &mut self,
        state: CaptureState,
        query: &gpui_kit::Entity<crate::query_workbench::QueryWorkbench>,
        is_named: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if state == CaptureState::QuerySidebarExpanded {
            let (schema, table) = resolve_table_pair(query.read(cx), is_named, 0, ("main", "orders"));
            let qualified = format!("{schema}.{table}");
            query.update(cx, |workbench, cx| {
                workbench.expand_capture_sidebar_table(&qualified, cx);
            });
        } else {
            query.update(cx, |workbench, cx| {
                workbench.set_capture_sidebar_filter("zz-no-such-object", window, cx);
            });
        }
        self.start_capture_settle(cx);
    }

    fn apply_table_or_diagram_capture(
        &mut self,
        state: CaptureState,
        query: &gpui_kit::Entity<crate::query_workbench::QueryWorkbench>,
        is_named: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (first_schema, first_table) = resolve_table_pair(query.read(cx), is_named, 0, ("main", "orders"));
        match state {
            CaptureState::TableDdl => {
                query.update(cx, |workbench, cx| {
                    workbench.open_table_ddl_preview(&first_schema, &first_table, window, cx);
                });
                self.set_capture_phase(CapturePhase::WaitTablePreview);
            }
            CaptureState::TableTabs | CaptureState::TableTabsSwitch => {
                let (second_schema, second_table) =
                    resolve_table_pair(query.read(cx), is_named, 1, ("main", "customers"));
                query.update(cx, |workbench, cx| {
                    workbench.open_capture_table_preview((&first_schema, &first_table), window, cx);
                    workbench.open_capture_table_preview((&second_schema, &second_table), window, cx);
                });
                self.set_capture_phase(CapturePhase::WaitTablePreview);
            }
            CaptureState::ErDiagram => {
                query.update(cx, |workbench, cx| {
                    workbench.open_capture_er_diagram(&first_schema, &first_table, cx);
                });
                self.start_capture_settle(cx);
            }
            CaptureState::ErDiagramInspector => {
                query.update(cx, |workbench, cx| {
                    workbench.open_capture_er_diagram(&first_schema, &first_table, cx);
                    workbench.select_first_er_diagram_relationship(cx);
                });
                self.start_capture_settle(cx);
            }
            CaptureState::ErDiagramEntities => {
                query.update(cx, |workbench, cx| {
                    workbench.open_capture_er_diagram(&first_schema, &first_table, cx);
                    workbench.show_er_diagram_entities_tab(cx);
                });
                self.start_capture_settle(cx);
            }
            _ => {
                query.update(cx, |workbench, cx| {
                    workbench.open_capture_table_preview((&first_schema, &first_table), window, cx);
                });
                self.set_capture_phase(CapturePhase::WaitTablePreview);
            }
        }
    }

    fn set_capture_phase(&mut self, phase: CapturePhase) {
        if let Some(capture) = &mut self.capture {
            capture.phase = phase;
        }
    }

    fn start_capture_settle(&mut self, cx: &mut Context<Self>) {
        let Some(capture) = &mut self.capture else {
            return;
        };
        if matches!(capture.phase, CapturePhase::Settling | CapturePhase::Done) {
            return;
        }
        capture.phase = CapturePhase::Settling;
        let state = capture.config.state;
        let delay = Duration::from_millis(capture.config.delay_ms);
        let output_path = capture.config.output_path.clone();
        tracing::info!(
            ?state,
            delay_ms = capture.config.delay_ms,
            "capture view ready; settling before screenshot"
        );
        cx.notify();
        capture.timer_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            run_capture_and_quit(&this, output_path, cx).await;
        }));
    }
}

async fn run_capture_and_quit(
    this: &gpui_kit::WeakEntity<MigrationShell>,
    output_path: PathBuf,
    cx: &mut gpui_kit::AsyncApp,
) {
    let already_done = this
        .update(cx, |shell, _| {
            let Some(capture) = &mut shell.capture else {
                return true;
            };
            if capture.phase == CapturePhase::Done {
                return true;
            }
            capture.phase = CapturePhase::Done;
            false
        })
        .unwrap_or(true);
    if already_done {
        return;
    }

    let result = cx
        .background_executor()
        .spawn(async move { capture_process_window(&output_path) })
        .await;
    if let Err(error) = result {
        tracing::error!(%error, "deterministic capture failed");
    }
    cx.update(|app| app.quit());
}

fn capture_process_window(output_path: &Path) -> Result<(), String> {
    if let Some(parent) = output_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|err| format!("failed to create capture directory: {err}"))?;
    }
    capture_window_to_png(output_path)?;
    let meta = std::fs::metadata(output_path)
        .map_err(|err| format!("capture output missing at {}: {err}", output_path.display()))?;
    if meta.len() == 0 {
        return Err(format!("capture output {} is empty", output_path.display()));
    }
    tracing::info!(path = %output_path.display(), bytes = meta.len(), "captured GPUI window PNG");
    Ok(())
}

#[cfg(target_os = "macos")]
const SWIFT_WINDOW_LOOKUP: &str = "\
import CoreGraphics
let pid = Int32(CommandLine.arguments[1]) ?? 0
let opts: CGWindowListOption = [.optionAll]
var bestWid: UInt32? = nil
var bestArea: Double = 0
if let list = CGWindowListCopyWindowInfo(opts, kCGNullWindowID) as? [[String: Any]] {
    for w in list {
        if let owner = w[kCGWindowOwnerPID as String] as? Int32, owner == pid,
           let layer = w[kCGWindowLayer as String] as? Int, layer == 0,
           let bounds = w[kCGWindowBounds as String] as? [String: Any],
           let width = bounds[\"Width\"] as? Double, width >= 200,
           let height = bounds[\"Height\"] as? Double, height >= 200,
           let wid = w[kCGWindowNumber as String] as? UInt32 {
            let area = width * height
            if area > bestArea {
                bestArea = area
                bestWid = wid
            }
        }
    }
}
if let wid = bestWid {
    print(wid)
}";

#[cfg(target_os = "macos")]
const SWIFT_SCREEN_LOCK_CHECK: &str = "\
import CoreGraphics
let dict = CGSessionCopyCurrentDictionary() as? [String: Any]
let locked = (dict?[\"CGSSessionScreenIsLocked\"] as? Int ?? 0) != 0
print(locked ? \"1\" : \"0\")";

#[cfg(target_os = "macos")]
fn capture_window_to_png(output_path: &Path) -> Result<(), String> {
    let pid = std::process::id();
    let wid = find_macos_window_id(pid)?;
    let output = Command::new("/usr/sbin/screencapture")
        .arg("-l")
        .arg(wid.to_string())
        .arg("-o")
        .arg("-x")
        .arg(output_path)
        .output()
        .map_err(|err| format!("failed to execute /usr/sbin/screencapture: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        if is_macos_screen_locked() {
            return Err(format!(
                "screencapture blocked for window {wid} (macOS screen locked): {stderr}"
            ));
        }
        return Err(format!(
            "screencapture exited with {} for window {wid}: {stderr}",
            output.status
        ));
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn capture_window_to_png(_output_path: &Path) -> Result<(), String> {
    Err("window capture is only implemented on macOS".to_owned())
}

#[cfg(target_os = "macos")]
fn is_macos_screen_locked() -> bool {
    Command::new("/usr/bin/swift")
        .arg("-e")
        .arg(SWIFT_SCREEN_LOCK_CHECK)
        .output()
        .ok()
        .is_some_and(|out| String::from_utf8_lossy(&out.stdout).trim() == "1")
}

#[cfg(target_os = "macos")]
fn find_macos_window_id(pid: u32) -> Result<u32, String> {
    let output = Command::new("/usr/bin/swift")
        .arg("-e")
        .arg(SWIFT_WINDOW_LOOKUP)
        .arg(pid.to_string())
        .output()
        .map_err(|err| format!("failed to invoke /usr/bin/swift for CGWindowID lookup: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("swift window lookup failed: {stderr}"));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .next()
        .and_then(|line| line.trim().parse::<u32>().ok())
        .ok_or_else(|| format!("no CGWindowID found for pid {pid}"))
}

#[cfg(test)]
#[path = "tests/capture_tests.rs"]
mod tests;
