use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::connection::ConnectionId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QueryHistoryStatus {
    Success,
    Failed,
    Cancelled,
}

impl QueryHistoryStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

/// Part of the app that sent a statement to the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuerySource {
    Editor,
    DataTools,
    SavedTask,
    /// The AI agent, with or without a confirmation by the user.
    Agent,
    /// DB Pro itself: sample data, or more rows of a statement that is already recorded.
    App,
}

impl QuerySource {
    pub const ALL: [Self; 5] = [Self::Editor, Self::DataTools, Self::SavedTask, Self::Agent, Self::App];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Editor => "editor",
            Self::DataTools => "data_tools",
            Self::SavedTask => "saved_task",
            Self::Agent => "agent",
            Self::App => "app",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|source| source.as_str() == value)
    }

    /// Whether the statement is one the user wrote and started or scheduled.
    pub fn is_user_run(self) -> bool {
        match self {
            Self::Editor | Self::DataTools | Self::SavedTask => true,
            Self::Agent | Self::App => false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryHistory {
    pub id: uuid::Uuid,
    pub connection_id: ConnectionId,
    pub sql: String,
    /// When the statement started.
    pub executed_at: chrono::DateTime<chrono::Utc>,
    pub duration_ms: u64,
    pub row_count: u64,
    pub database: Option<String>,
    pub schema: Option<String>,
    pub status: QueryHistoryStatus,
    /// Server error text for a failed statement, already credential-redacted (#600).
    pub error_message: Option<String>,
    /// SQLSTATE of the failure, when the engine reported one.
    pub sqlstate: Option<String>,
    /// `None` for entries saved before the source was recorded.
    pub source: Option<QuerySource>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedQuery {
    pub id: uuid::Uuid,
    pub connection_id: ConnectionId,
    pub name: String,
    pub sql: String,
    pub folder: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedQueryFolder {
    pub id: uuid::Uuid,
    pub connection_id: ConnectionId,
    pub name: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: uuid::Uuid,
    pub name: String,
    pub default_connection_id: Option<ConnectionId>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarTableNameFilter {
    #[serde(default)]
    pub include: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
}

impl SidebarTableNameFilter {
    pub fn is_empty(&self) -> bool {
        self.include.is_empty() && self.exclude.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarVirtualGroup {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub tables: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarVirtualGroupConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub groups: Vec<SidebarVirtualGroup>,
}

impl SidebarVirtualGroupConfig {
    pub fn is_empty(&self) -> bool {
        !self.enabled && self.groups.is_empty()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidebarObjectInfoMode {
    #[default]
    RowCount,
    ColumnCount,
    Hidden,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidebarDoubleClickAction {
    #[default]
    ToggleExpand,
    ViewData,
    PeekStructure,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidebarDensity {
    #[default]
    Normal,
    Compact,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarPreferences {
    #[serde(default)]
    pub info_mode: SidebarObjectInfoMode,
    #[serde(default)]
    pub double_click_action: SidebarDoubleClickAction,
    #[serde(default)]
    pub density: SidebarDensity,
    #[serde(default)]
    pub hidden_table_prefixes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub theme: String,
    pub language: String,
    pub default_connection_id: Option<String>,
    pub page_size: u32,
    #[serde(default = "default_true")]
    pub confirm_destructive_queries: bool,
    #[serde(default = "default_true")]
    pub restore_tabs_on_startup: bool,
    /// Ask GitHub for a newer release when the desktop app starts.
    #[serde(default = "default_true")]
    pub check_for_updates: bool,
    /// Close a database connection nobody has used for this long. 0 never closes one.
    #[serde(default = "default_idle_disconnect_minutes")]
    pub idle_disconnect_minutes: u32,
    /// Memory one query tab may keep for result rows, in MiB. 0 sets no limit.
    #[serde(default = "default_result_memory_mb")]
    pub result_memory_mb: u32,
    #[serde(default = "default_editor_font_size")]
    pub editor_font_size: f32,
    #[serde(default = "default_ui_zoom")]
    pub ui_zoom: f32,
    #[serde(default = "default_tab_width")]
    pub tab_width: u8,
    #[serde(default)]
    pub reduce_motion: bool,
    #[serde(default)]
    pub keybindings: BTreeMap<String, String>,
    #[serde(default)]
    pub pinned_tables: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub sidebar_table_filters: BTreeMap<String, SidebarTableNameFilter>,
    #[serde(default)]
    pub sidebar_virtual_groups: BTreeMap<String, SidebarVirtualGroupConfig>,
    #[serde(default)]
    pub sidebar_preferences: SidebarPreferences,
}

fn default_true() -> bool {
    true
}

fn default_idle_disconnect_minutes() -> u32 {
    15
}

fn default_result_memory_mb() -> u32 {
    256
}

fn default_editor_font_size() -> f32 {
    14.0
}

fn default_ui_zoom() -> f32 {
    1.0
}

fn default_tab_width() -> u8 {
    2
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            language: "en".into(),
            default_connection_id: None,
            page_size: 500,
            confirm_destructive_queries: default_true(),
            restore_tabs_on_startup: default_true(),
            check_for_updates: default_true(),
            idle_disconnect_minutes: default_idle_disconnect_minutes(),
            result_memory_mb: default_result_memory_mb(),
            editor_font_size: default_editor_font_size(),
            ui_zoom: default_ui_zoom(),
            tab_width: default_tab_width(),
            reduce_motion: false,
            keybindings: BTreeMap::new(),
            pinned_tables: BTreeMap::new(),
            sidebar_table_filters: BTreeMap::new(),
            sidebar_virtual_groups: BTreeMap::new(),
            sidebar_preferences: SidebarPreferences::default(),
        }
    }
}

#[cfg(test)]
#[path = "tests/history_tests.rs"]
mod tests;
