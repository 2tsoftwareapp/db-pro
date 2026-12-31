use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use db_pro_core::domain::history::Settings;
use db_pro_core::ports::SettingsRepository;
use db_pro_protocol::UiConnectionSummary;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{AppContext as _, Context, Entity, EventEmitter, SharedString, Subscription, Window};
use tokio::runtime::Handle;

use crate::app::i18n::{tr, UiLanguage};
use crate::app::keybindings::{reset_all, reset_one, save_override};
use crate::app::preferences::{apply_language, apply_reduce_motion, apply_theme_preference, AppSettings};

mod keybindings_view;
mod profile;
mod view;

pub(crate) use profile::ProfilePort;

const MIN_PAGE_SIZE: u32 = 25;
const MAX_PAGE_SIZE: u32 = 1000;
const MIN_FONT_SIZE: f32 = 10.0;
const MAX_FONT_SIZE: f32 = 24.0;
const MIN_TAB_WIDTH: u8 = 2;
const MAX_TAB_WIDTH: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsEvent {
    Close,
    /// Connections may have changed.
    ProfileImported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SettingsSection {
    #[default]
    General,
    Appearance,
    Database,
    Editor,
    DataGrid,
    Keybindings,
    Plugins,
    DataSharing,
    Language,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::settings) enum PluginsTab {
    #[default]
    Installed,
    Marketplace,
    NativeEngines,
}

impl PluginsTab {
    pub(in crate::settings) const ALL: [Self; 3] = [Self::Installed, Self::Marketplace, Self::NativeEngines];

    pub(in crate::settings) fn label(self) -> &'static str {
        match self {
            Self::Installed => "Installed",
            Self::Marketplace => "Marketplace",
            Self::NativeEngines => "Native Rust Engines",
        }
    }
}

pub(in crate::settings) struct BundledPlugin {
    pub(in crate::settings) id: &'static str,
    pub(in crate::settings) name: &'static str,
    pub(in crate::settings) category: &'static str,
    pub(in crate::settings) version: &'static str,
    pub(in crate::settings) summary: &'static str,
    pub(in crate::settings) details: &'static str,
    pub(in crate::settings) is_engine: bool,
    pub(in crate::settings) core_locked: bool,
}

pub(in crate::settings) const BUNDLED_PLUGINS: [BundledPlugin; 10] = [
    BundledPlugin {
        id: "pg-engine",
        name: "PostgreSQL & Cloud SQL",
        category: "Engine",
        version: "Bundled 1.0",
        summary: "Native async driver, EXPLAIN plan, RLS, FDW, HypoPG advisor",
        details: "Full PostgreSQL protocol support with streaming grids, DDL inspection, and cloud IAM presets.",
        is_engine: true,
        core_locked: true,
    },
    BundledPlugin {
        id: "sqlite-engine",
        name: "SQLite 3 (Embedded)",
        category: "Engine",
        version: "Bundled 1.0",
        summary: "Zero-config local DB, 1-click Demo SQLite, instant introspection",
        details: "Embedded SQLite 3 compiled directly in Rust with WAL support and local schema inspection.",
        is_engine: true,
        core_locked: true,
    },
    BundledPlugin {
        id: "mysql-engine",
        name: "MySQL / MariaDB",
        category: "Engine",
        version: "Bundled 1.0",
        summary: "Full schema browser, inline data editor, table copy & export",
        details: "Native MySQL & MariaDB driver with TLS verification, routine browsing, and grid editing.",
        is_engine: true,
        core_locked: true,
    },
    BundledPlugin {
        id: "mssql-engine",
        name: "Microsoft SQL Server & Azure SQL",
        category: "Engine",
        version: "Bundled 1.0",
        summary: "Native TDS protocol, schema explorer, query workbench",
        details: "Pure-Rust TDS connectivity for SQL Server and Azure SQL Database instances.",
        is_engine: true,
        core_locked: true,
    },
    BundledPlugin {
        id: "oracle-mongo",
        name: "Oracle & MongoDB",
        category: "Engine",
        version: "Bundled 1.0",
        summary: "Enterprise Oracle SQL & native MongoDB collection workbench",
        details: "Supports Oracle service names and MongoDB standard/SRV URIs with document inspection.",
        is_engine: true,
        core_locked: false,
    },
    BundledPlugin {
        id: "ai-sql-agent",
        name: "AI SQL Agent",
        category: "AI",
        version: "Bundled 1.0",
        summary: "Context-aware SQL generation, schema Q&A, safe confirmation flow",
        details: "Attaches schema context and active SQL locally with explicit review before write execution.",
        is_engine: false,
        core_locked: false,
    },
    BundledPlugin {
        id: "safe-journal",
        name: "Safe Change Journal",
        category: "Safety",
        version: "Bundled 1.0",
        summary: "1-click Undo, conflict detection, and Production Guard",
        details: "Tracks staged table edits and protects production data sources with confirmation prompts.",
        is_engine: false,
        core_locked: true,
    },
    BundledPlugin {
        id: "index-advisor",
        name: "Index & Query Advisor",
        category: "Perf",
        version: "Bundled 1.0",
        summary: "EXPLAIN plan diagnostics & what-if index recommendations",
        details: "Analyzes PostgreSQL and SQLite query plans to highlight sequential scans and index gaps.",
        is_engine: false,
        core_locked: false,
    },
    BundledPlugin {
        id: "subset-clone",
        name: "Masked Subset Clone",
        category: "Data",
        version: "Bundled 1.0",
        summary: "FK-preserving PII-masked dataset cloning via YAML recipes",
        details: "Creates compact development snapshots while preserving referential integrity and masking PII.",
        is_engine: false,
        core_locked: false,
    },
    BundledPlugin {
        id: "er-schema-diff",
        name: "ER Diagram & Schema Compare",
        category: "Tools",
        version: "Bundled 1.0",
        summary: "Interactive table graph, live diff & migration SQL generator",
        details: "Visualizes foreign-key topology and generates ordered DDL migration scripts.",
        is_engine: false,
        core_locked: false,
    },
];

impl SettingsSection {
    #[allow(dead_code)]
    pub(crate) const ALL: [Self; 9] = [
        Self::General,
        Self::Appearance,
        Self::Database,
        Self::Editor,
        Self::DataGrid,
        Self::Keybindings,
        Self::Plugins,
        Self::DataSharing,
        Self::Language,
    ];

    pub(in crate::settings) fn icon(self) -> gpui_kit::assets::IconName {
        use gpui_kit::assets::IconName;
        match self {
            Self::General | Self::Database => IconName::Database,
            Self::Appearance => IconName::Palette,
            Self::Editor => IconName::Code,
            Self::DataGrid => IconName::Table,
            Self::Keybindings => IconName::Keyboard,
            Self::Plugins => IconName::Blocks,
            Self::DataSharing => IconName::ShieldCheck,
            Self::Language => IconName::Globe,
        }
    }

    pub(in crate::settings) fn label(self) -> String {
        match self {
            Self::General => tr("settings.section_general"),
            Self::Appearance => tr("settings.section_appearance"),
            Self::Database => tr("gpui.section_database"),
            Self::Editor => tr("settings.section_editor"),
            Self::DataGrid => tr("settings.section_data_grid"),
            Self::Keybindings => tr("settings.section_keybindings"),
            Self::Plugins => tr("gpui.section_plugins"),
            Self::DataSharing => tr("gpui.section_data_sharing"),
            Self::Language => tr("gpui.section_language"),
        }
    }

    pub(in crate::settings) fn breadcrumb(self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::General | Self::Database => ("Database", Some("General")),
            Self::Appearance => ("Appearance & Behavior", Some("Appearance")),
            Self::DataSharing => ("Appearance & Behavior", Some("Data Sharing")),
            Self::Editor => ("Editor", None),
            Self::DataGrid => ("Data Grid", None),
            Self::Keybindings => ("Keymap", None),
            Self::Plugins => ("Plugins", None),
            Self::Language => ("Language", None),
        }
    }
}

pub(crate) fn section_from_key(key: &str) -> SettingsSection {
    match key.trim().to_ascii_lowercase().as_str() {
        "appearance" | "appearance_behavior" => SettingsSection::Appearance,
        "database" => SettingsSection::Database,
        "editor" => SettingsSection::Editor,
        "data_grid" | "datagrid" => SettingsSection::DataGrid,
        "keybindings" | "keymap" => SettingsSection::Keybindings,
        "plugins" => SettingsSection::Plugins,
        "data_sharing" | "datasharing" => SettingsSection::DataSharing,
        "language" => SettingsSection::Language,
        _ => SettingsSection::General,
    }
}

#[derive(Default)]
struct PendingInputs {
    editor: Option<(SharedString, SharedString)>,
    page_size: Option<SharedString>,
}

impl PendingInputs {
    fn against(
        current: &Settings,
        editor: Option<(SharedString, SharedString)>,
        page_size: Option<SharedString>,
    ) -> Self {
        Self {
            editor: editor.filter(|(font, tab)| {
                font.trim().parse::<f32>().ok() != Some(current.editor_font_size)
                    || tab.trim().parse::<u8>().ok() != Some(current.tab_width)
            }),
            page_size: page_size.filter(|raw| raw.trim().parse::<u32>().ok() != Some(current.page_size)),
        }
    }

    fn is_empty(&self) -> bool {
        self.editor.is_none() && self.page_size.is_none()
    }

    fn validate(self) -> Result<Option<(SettingsUpdate, &'static str)>, String> {
        let editor = self
            .editor
            .map(|(font, tab)| parse_editor_settings(&font, &tab))
            .transpose()?;
        let page_size = self.page_size.map(|raw| parse_page_size(&raw)).transpose()?;
        Ok(match (editor, page_size) {
            (Some((font_size, tab_width)), Some(page_size)) => Some((
                SettingsUpdate::EditorAndPageSize((font_size, tab_width), page_size),
                "Editor and data grid settings saved",
            )),
            (Some((font_size, tab_width)), None) => {
                Some((SettingsUpdate::Editor { font_size, tab_width }, "Editor settings saved"))
            }
            (None, Some(page_size)) => Some((SettingsUpdate::PageSize { page_size }, "Data grid settings saved")),
            (None, None) => None,
        })
    }
}

enum SettingsUpdate {
    Theme { theme: String },
    ReduceMotion { reduce_motion: bool },
    DefaultConnection { connection_id: Option<String> },
    RestoreTabs { restore: bool },
    CheckForUpdates { check: bool },
    Editor { font_size: f32, tab_width: u8 },
    PageSize { page_size: u32 },
    EditorAndPageSize((f32, u8), u32),
    IdleDisconnect { minutes: u32 },
    ResultMemory { megabytes: u32 },
    Language { language: String },
    Keybindings { overrides: BTreeMap<String, String> },
}

impl SettingsUpdate {
    fn apply(self, settings: &mut Settings) {
        match self {
            Self::Theme { theme } => settings.theme = theme,
            Self::ReduceMotion { reduce_motion } => settings.reduce_motion = reduce_motion,
            Self::DefaultConnection { connection_id } => settings.default_connection_id = connection_id,
            Self::RestoreTabs { restore } => settings.restore_tabs_on_startup = restore,
            Self::CheckForUpdates { check } => settings.check_for_updates = check,
            Self::Editor { font_size, tab_width } => {
                settings.editor_font_size = font_size;
                settings.tab_width = tab_width;
            }
            Self::PageSize { page_size } => settings.page_size = page_size,
            Self::EditorAndPageSize((font_size, tab_width), page_size) => {
                Self::Editor { font_size, tab_width }.apply(settings);
                Self::PageSize { page_size }.apply(settings);
            }
            Self::IdleDisconnect { minutes } => settings.idle_disconnect_minutes = minutes,
            Self::ResultMemory { megabytes } => settings.result_memory_mb = megabytes,
            Self::Language { language } => settings.language = language,
            Self::Keybindings { overrides } => settings.keybindings = overrides,
        }
    }
}

impl EventEmitter<SettingsEvent> for SettingsPanel {}

const CHECKING_FOR_UPDATES: &str = "Checking for updates\u{2026}";

pub(crate) struct SettingsPanel {
    pub(in crate::settings) profile: profile::ProfileState,
    pub(in crate::settings) update_status: Option<String>,
    pub(in crate::settings) update_page_url: Option<String>,
    pub(in crate::settings) connection: Option<UiConnectionSummary>,
    store: Arc<dyn SettingsRepository>,
    runtime_handle: Handle,
    pub(in crate::settings) section: SettingsSection,
    pub(in crate::settings) settings: Option<Settings>,
    pub(in crate::settings) nav_search_input: Option<Entity<InputState>>,
    pub(in crate::settings) plugins_search_input: Option<Entity<InputState>>,
    pub(in crate::settings) plugins_tab: PluginsTab,
    pub(in crate::settings) selected_plugin_id: &'static str,
    pub(in crate::settings) disabled_plugins: BTreeSet<&'static str>,
    pub(in crate::settings) appearance_group_expanded: bool,
    pub(in crate::settings) database_group_expanded: bool,
    pub(in crate::settings) page_size_input: Option<Entity<InputState>>,
    pub(in crate::settings) font_size_input: Option<Entity<InputState>>,
    pub(in crate::settings) tab_width_input: Option<Entity<InputState>>,
    pub(in crate::settings) keybindings_search_input: Option<Entity<InputState>>,
    pub(in crate::settings) keybinding_edit_id: Option<String>,
    pub(in crate::settings) keybinding_edit_input: Option<Entity<InputState>>,
    input_subscriptions: Vec<Subscription>,
    load_started: bool,
    pub(in crate::settings) loading: bool,
    pub(in crate::settings) saving: bool,
    pub(in crate::settings) notice: Option<String>,
    pub(in crate::settings) error: Option<String>,
    pub(in crate::settings) diagnostics_export_in_progress: bool,
}

impl SettingsPanel {
    pub(crate) fn new(
        connection: UiConnectionSummary,
        store: Arc<dyn SettingsRepository>,
        runtime_handle: Handle,
    ) -> Self {
        Self::with_connection(Some(connection), store, runtime_handle)
    }

    pub(crate) fn new_standalone(store: Arc<dyn SettingsRepository>, runtime_handle: Handle) -> Self {
        Self::with_connection(None, store, runtime_handle)
    }

    fn with_connection(
        connection: Option<UiConnectionSummary>,
        store: Arc<dyn SettingsRepository>,
        runtime_handle: Handle,
    ) -> Self {
        Self {
            connection,
            store,
            runtime_handle,
            section: SettingsSection::General,
            settings: None,
            nav_search_input: None,
            plugins_search_input: None,
            plugins_tab: PluginsTab::Installed,
            selected_plugin_id: BUNDLED_PLUGINS[0].id,
            disabled_plugins: BTreeSet::new(),
            appearance_group_expanded: true,
            database_group_expanded: true,
            page_size_input: None,
            font_size_input: None,
            tab_width_input: None,
            keybindings_search_input: None,
            keybinding_edit_id: None,
            keybinding_edit_input: None,
            input_subscriptions: Vec::new(),
            load_started: false,
            profile: Default::default(),
            update_status: None,
            update_page_url: None,
            loading: false,
            saving: false,
            notice: None,
            error: None,
            diagnostics_export_in_progress: false,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn open_section_key(&mut self, key: &str, cx: &mut Context<Self>) {
        self.section = section_from_key(key);
        if matches!(self.section, SettingsSection::Appearance | SettingsSection::DataSharing) {
            self.appearance_group_expanded = true;
        } else if matches!(self.section, SettingsSection::General | SettingsSection::Database) {
            self.database_group_expanded = true;
        }
        cx.notify();
    }

    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.load_started {
            return;
        }
        self.load_started = true;
        self.loading = true;
        self.error = None;
        self.notice = None;

        let store = Arc::clone(&self.store);
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.runtime_handle.spawn(async move {
            let result = store.load().await.map_err(|error| error.to_string());
            let _ = sender.send(result);
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("Settings load worker stopped before replying".to_owned()));
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok(mut settings) => {
                        normalize_settings(&mut settings);
                        this.settings = Some(settings);
                        this.error = None;
                    }
                    Err(error) => {
                        this.error = Some(format!("Could not load settings: {error}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(in crate::settings) fn reset_load_state(&mut self) {
        self.load_started = false;
        self.loading = false;
        self.nav_search_input = None;
        self.plugins_search_input = None;
        self.page_size_input = None;
        self.font_size_input = None;
        self.tab_width_input = None;
        self.keybindings_search_input = None;
        self.keybinding_edit_id = None;
        self.keybinding_edit_input = None;
        self.input_subscriptions.clear();
        self.notice = None;
        self.error = None;
    }

    pub(in crate::settings) fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.nav_search_input.is_none() {
            let state = self.spawn_input("", &tr("gpui.settings_search_placeholder"), window, cx);
            self.nav_search_input = Some(state);
        }
        if self.plugins_search_input.is_none() {
            let state = self.spawn_input("", "Search bundled plugins…", window, cx);
            self.plugins_search_input = Some(state);
        }
        let Some(settings) = self.settings.clone() else {
            return;
        };
        if self.page_size_input.is_none() {
            let state = self.spawn_input(&settings.page_size.to_string(), "Rows per page", window, cx);
            self.page_size_input = Some(state);
        }
        if self.font_size_input.is_none() {
            let state = self.spawn_input(&format!("{}", settings.editor_font_size), "14", window, cx);
            self.font_size_input = Some(state);
        }
        if self.tab_width_input.is_none() {
            let state = self.spawn_input(&settings.tab_width.to_string(), "2", window, cx);
            self.tab_width_input = Some(state);
        }
        if self.keybindings_search_input.is_none() {
            let state = self.spawn_input("", &tr("gpui.keybindings_search"), window, cx);
            self.keybindings_search_input = Some(state);
        }
    }

    fn spawn_input(
        &mut self,
        initial: &str,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let initial = initial.to_owned();
        let placeholder = placeholder.to_owned();
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(initial)
        });
        let subscription = cx.subscribe(&state, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.input_subscriptions.push(subscription);
        state
    }

    pub(in crate::settings) fn set_theme_mode(&mut self, theme: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        apply_theme_preference(theme, Some(window), cx);
        self.save_settings(
            SettingsUpdate::Theme {
                theme: theme.to_owned(),
            },
            "Appearance settings saved",
            cx,
        );
    }

    pub(in crate::settings) fn set_reduce_motion(&mut self, reduce_motion: bool, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        apply_reduce_motion(reduce_motion, cx);
        self.save_settings(
            SettingsUpdate::ReduceMotion { reduce_motion },
            "Motion preference saved",
            cx,
        );
    }

    pub(in crate::settings) fn set_restore_tabs(&mut self, restore: bool, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        self.save_settings(SettingsUpdate::RestoreTabs { restore }, "Startup settings saved", cx);
    }

    pub(in crate::settings) fn set_check_for_updates(&mut self, check: bool, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        self.save_settings(SettingsUpdate::CheckForUpdates { check }, "Startup settings saved", cx);
    }

    pub(in crate::settings) fn set_idle_disconnect(&mut self, minutes: u32, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        self.save_settings(
            SettingsUpdate::IdleDisconnect { minutes },
            "Connection settings saved",
            cx,
        );
    }

    pub(in crate::settings) fn set_result_memory(&mut self, megabytes: u32, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        self.save_settings(
            SettingsUpdate::ResultMemory { megabytes },
            "Data grid settings saved",
            cx,
        );
    }

    /// The check the user asked for, which also says when there is nothing new or no network.
    pub(in crate::settings) fn check_for_updates_now(&mut self, cx: &mut Context<Self>) {
        if self.update_status.as_deref() == Some(CHECKING_FOR_UPDATES) {
            return;
        }
        self.update_status = Some(CHECKING_FOR_UPDATES.to_owned());
        self.update_page_url = None;
        cx.notify();
        let check = self
            .runtime_handle
            .spawn(db_pro_runtime::check_for_update(env!("CARGO_PKG_VERSION")));
        cx.spawn(async move |this, cx| {
            let mut page_url = None;
            let status = match check.await {
                Ok(Ok(Some(update))) => {
                    page_url = Some(update.page_url);
                    format!("{} is available.", update.version)
                }
                Ok(Ok(None)) => "DB Pro is up to date.".to_owned(),
                Ok(Err(error)) => format!("Could not check for updates: {error}"),
                Err(error) => format!("Could not check for updates: {error}"),
            };
            let shown = this.update(cx, |panel, cx| {
                panel.update_status = Some(status);
                panel.update_page_url = page_url;
                cx.notify();
            });
            if let Err(error) = shown {
                tracing::debug!(%error, "settings closed before the update check finished");
            }
        })
        .detach();
    }

    pub(in crate::settings) fn toggle_default_connection(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        let Some(connection) = &self.connection else {
            return;
        };
        let is_default = self
            .settings
            .as_ref()
            .and_then(|settings| settings.default_connection_id.as_deref())
            == Some(connection.id.as_str());
        let (connection_id, notice) = if is_default {
            (None, "Startup default connection cleared")
        } else {
            (Some(connection.id.clone()), "Startup default connection saved")
        };
        self.save_settings(SettingsUpdate::DefaultConnection { connection_id }, notice, cx);
    }

    fn pending_inputs(&self, cx: &Context<Self>) -> PendingInputs {
        let Some(current) = &self.settings else {
            return PendingInputs::default();
        };
        let value = |input: &Entity<InputState>| input.read(cx).value();
        let editor = self.font_size_input.as_ref().zip(self.tab_width_input.as_ref());
        PendingInputs::against(
            current,
            editor.map(|(font, tab)| (value(font), value(tab))),
            self.page_size_input.as_ref().map(value),
        )
    }

    pub(in crate::settings) fn flush_pending_inputs(&mut self, cx: &mut Context<Self>) {
        match self.pending_inputs(cx).validate() {
            Ok(Some((update, notice))) => self.save_settings(update, notice, cx),
            Ok(None) => {}
            Err(message) => self.fail_validation(message, cx),
        }
    }

    pub(in crate::settings) fn reset_pending_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = self.settings.clone() else {
            return;
        };
        if let Some(input) = &self.font_size_input {
            input.update(cx, |s, cx| {
                s.set_value(format!("{}", settings.editor_font_size), window, cx)
            });
        }
        if let Some(input) = &self.tab_width_input {
            input.update(cx, |s, cx| s.set_value(settings.tab_width.to_string(), window, cx));
        }
        if let Some(input) = &self.page_size_input {
            input.update(cx, |s, cx| s.set_value(settings.page_size.to_string(), window, cx));
        }
        self.error = None;
    }

    pub(in crate::settings) fn save_editor_settings(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        let Some((font, tab)) = self.font_size_input.as_ref().zip(self.tab_width_input.as_ref()) else {
            return;
        };
        match parse_editor_settings(&font.read(cx).value(), &tab.read(cx).value()) {
            Ok((font_size, tab_width)) => self.save_settings(
                SettingsUpdate::Editor { font_size, tab_width },
                "Editor settings saved",
                cx,
            ),
            Err(message) => self.fail_validation(message, cx),
        }
    }

    pub(in crate::settings) fn save_page_size(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        let Some(input) = &self.page_size_input else {
            return;
        };
        match parse_page_size(&input.read(cx).value()) {
            Ok(page_size) => self.save_settings(SettingsUpdate::PageSize { page_size }, "Data grid settings saved", cx),
            Err(message) => self.fail_validation(message, cx),
        }
    }

    pub(in crate::settings) fn set_language(&mut self, language: UiLanguage, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        language.apply();
        self.save_settings(
            SettingsUpdate::Language {
                language: language.code().to_owned(),
            },
            "Language settings saved",
            cx,
        );
    }

    pub(in crate::settings) fn apply_editor_preset(
        &mut self,
        font_size: f32,
        tab_width: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.loading || self.saving {
            return;
        }
        if let Some(input) = &self.font_size_input {
            input.update(cx, |state, cx| state.set_value(format!("{font_size}"), window, cx));
        }
        if let Some(input) = &self.tab_width_input {
            input.update(cx, |state, cx| state.set_value(tab_width.to_string(), window, cx));
        }
        self.save_settings(
            SettingsUpdate::Editor { font_size, tab_width },
            "Editor settings saved",
            cx,
        );
    }

    pub(in crate::settings) fn apply_page_size_preset(
        &mut self,
        page_size: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.loading || self.saving {
            return;
        }
        if let Some(input) = &self.page_size_input {
            input.update(cx, |state, cx| state.set_value(page_size.to_string(), window, cx));
        }
        self.save_settings(SettingsUpdate::PageSize { page_size }, "Data grid settings saved", cx);
    }

    pub(in crate::settings) fn toggle_plugin_enabled(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if BUNDLED_PLUGINS
            .iter()
            .any(|plugin| plugin.id == id && plugin.core_locked)
        {
            self.notice = Some("Core bundled drivers remain enabled.".to_owned());
            cx.notify();
            return;
        }
        if !self.disabled_plugins.remove(id) {
            self.disabled_plugins.insert(id);
        }
        cx.notify();
    }

    pub(in crate::settings) fn begin_edit_keybinding(
        &mut self,
        command_id: &str,
        current_chord: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keybinding_edit_id = Some(command_id.to_owned());
        self.keybinding_edit_input =
            Some(self.spawn_input(current_chord, &tr("gpui.keybindings_record_hint"), window, cx));
        self.error = None;
        cx.notify();
    }

    pub(in crate::settings) fn record_keybinding_chord(
        &mut self,
        chord: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(input) = &self.keybinding_edit_input {
            input.update(cx, |state, cx| state.set_value(chord, window, cx));
            cx.notify();
        }
    }

    pub(in crate::settings) fn cancel_edit_keybinding(&mut self, cx: &mut Context<Self>) {
        self.keybinding_edit_id = None;
        self.keybinding_edit_input = None;
        self.error = None;
        cx.notify();
    }

    pub(in crate::settings) fn commit_keybinding_edit(&mut self, command_id: &str, cx: &mut Context<Self>) {
        let Some(input) = self.keybinding_edit_input.clone() else {
            return;
        };
        let draft = input.read(cx).value().to_string();
        let mut overrides = self
            .settings
            .as_ref()
            .map(|s| s.keybindings.clone())
            .unwrap_or_default();
        if let Err(err) = save_override(&mut overrides, command_id, &draft) {
            self.fail_validation(err, cx);
            return;
        }
        self.keybinding_edit_id = None;
        self.keybinding_edit_input = None;
        self.save_settings(SettingsUpdate::Keybindings { overrides }, "Keybinding saved", cx);
    }

    pub(in crate::settings) fn reset_keybinding(&mut self, command_id: &str, cx: &mut Context<Self>) {
        let mut overrides = self
            .settings
            .as_ref()
            .map(|s| s.keybindings.clone())
            .unwrap_or_default();
        if reset_one(&mut overrides, command_id) {
            self.save_settings(
                SettingsUpdate::Keybindings { overrides },
                "Keybinding reset to default",
                cx,
            );
        }
    }

    pub(in crate::settings) fn reset_all_keybindings(&mut self, cx: &mut Context<Self>) {
        let mut overrides = self
            .settings
            .as_ref()
            .map(|s| s.keybindings.clone())
            .unwrap_or_default();
        if reset_all(&mut overrides) {
            self.keybinding_edit_id = None;
            self.keybinding_edit_input = None;
            self.save_settings(
                SettingsUpdate::Keybindings { overrides },
                "All keybindings reset to defaults",
                cx,
            );
        }
    }

    pub(in crate::settings) fn export_diagnostics_bundle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.diagnostics_export_in_progress {
            return;
        }
        self.diagnostics_export_in_progress = true;
        self.error = None;
        self.notice = None;
        cx.notify();

        let file_name = format!("db-pro-diagnostics-{}.zip", chrono::Utc::now().format("%Y%m%d-%H%M%S"));
        cx.spawn_in(window, async move |this, cx| {
            let file = rfd::AsyncFileDialog::new()
                .set_title("Save Diagnostics Bundle")
                .set_file_name(&file_name)
                .add_filter("Zip archive", &["zip"])
                .save_file()
                .await;
            let result = match file {
                Some(file) => {
                    let path = file.path().to_path_buf();
                    let export = cx.background_executor().spawn(async move {
                        let data_dir = db_pro_runtime::resolve_data_dir();
                        db_pro_runtime::build_diagnostics_bundle(&data_dir, &path, env!("CARGO_PKG_VERSION"))
                            .map(|()| path)
                            .map_err(|error| error.to_string())
                    });
                    Some(export.await)
                }
                None => None,
            };
            let _ = this.update(cx, |this, cx| {
                this.diagnostics_export_in_progress = false;
                match result {
                    Some(Ok(path)) => {
                        this.notice = Some(format!("Diagnostics bundle saved to {}", path.display()));
                        this.error = None;
                    }
                    Some(Err(message)) => {
                        this.error = Some(message);
                        this.notice = None;
                    }
                    None => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn fail_validation(&mut self, message: String, cx: &mut Context<Self>) {
        self.error = Some(message);
        self.notice = None;
        cx.notify();
    }

    fn save_settings(&mut self, update: SettingsUpdate, success_notice: &'static str, cx: &mut Context<Self>) {
        self.saving = true;
        self.error = None;
        self.notice = None;

        let store = Arc::clone(&self.store);
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.runtime_handle.spawn(async move {
            let result = match store.load().await {
                Ok(mut settings) => {
                    update.apply(&mut settings);
                    match store.save(&settings).await {
                        Ok(()) => Ok(settings),
                        Err(error) => Err(error.to_string()),
                    }
                }
                Err(error) => Err(error.to_string()),
            };
            let _ = sender.send(result);
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("Settings save worker stopped before replying".to_owned()));
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                match result {
                    Ok(mut settings) => {
                        normalize_settings(&mut settings);
                        apply_language(&settings);
                        apply_reduce_motion(settings.reduce_motion, cx);
                        cx.set_global(AppSettings(settings.clone()));
                        this.settings = Some(settings);
                        this.notice = Some(success_notice.to_owned());
                    }
                    Err(error) => {
                        this.error = Some(format!("Could not save settings: {error}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

fn parse_editor_settings(font: &str, tab: &str) -> Result<(f32, u8), String> {
    let font_size = font
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|value| (MIN_FONT_SIZE..=MAX_FONT_SIZE).contains(value))
        .ok_or_else(|| format!("Editor font size must be between {MIN_FONT_SIZE} and {MAX_FONT_SIZE} px."))?;
    let tab_width = tab
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|value| (MIN_TAB_WIDTH..=MAX_TAB_WIDTH).contains(value))
        .ok_or_else(|| format!("Tab width must be from {MIN_TAB_WIDTH} to {MAX_TAB_WIDTH} spaces."))?;
    Ok((font_size, tab_width))
}

fn parse_page_size(raw: &str) -> Result<u32, String> {
    raw.trim()
        .parse::<u32>()
        .ok()
        .filter(|value| (MIN_PAGE_SIZE..=MAX_PAGE_SIZE).contains(value))
        .ok_or_else(|| format!("Rows per page must be a whole number from {MIN_PAGE_SIZE} to {MAX_PAGE_SIZE}."))
}

fn normalize_settings(settings: &mut Settings) {
    settings.page_size = settings.page_size.clamp(MIN_PAGE_SIZE, MAX_PAGE_SIZE);
    settings.editor_font_size = settings.editor_font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
    settings.ui_zoom = crate::app::theme::sanitize_ui_zoom(settings.ui_zoom);
    settings.tab_width = settings.tab_width.clamp(MIN_TAB_WIDTH, MAX_TAB_WIDTH);
}

pub(in crate::settings) fn filter_plugins(query: &str, tab: PluginsTab) -> Vec<&'static BundledPlugin> {
    let q = query.trim().to_ascii_lowercase();
    BUNDLED_PLUGINS
        .iter()
        .filter(|plugin| tab != PluginsTab::NativeEngines || plugin.is_engine)
        .filter(|plugin| {
            q.is_empty()
                || plugin.name.to_ascii_lowercase().contains(&q)
                || plugin.category.to_ascii_lowercase().contains(&q)
                || plugin.summary.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

pub(in crate::settings) fn nav_matches(filter: &str, label: &str, keywords: &str) -> bool {
    let q = filter.trim().to_ascii_lowercase();
    q.is_empty() || label.to_ascii_lowercase().contains(&q) || keywords.to_ascii_lowercase().contains(&q)
}

#[cfg(test)]
#[path = "tests/settings_tests.rs"]
mod tests;
