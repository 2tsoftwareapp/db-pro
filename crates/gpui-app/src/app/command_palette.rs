//! Quick Open (`mod+p` / `mod+k`) and Command Palette (`mod+shift+p`) with scored ranking.

mod candidates;
mod view;

use std::sync::Arc;

use db_pro_protocol::{UiConnectionSummary, UiQueryHistoryEntry, UiSavedQuerySummary, UiSchemaSummary};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::command::CommandState;
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};

#[allow(unused_imports)]
pub(crate) use self::candidates::score_quick_open;
use self::candidates::{
    append_workspace_command_entries, collapse_whitespace, collect_cached_candidates, collect_catalog_command_entries,
};
#[allow(unused_imports)]
pub(super) use self::candidates::{format_open_column_sql, format_open_table_sql, rank_quick_open_candidates};
use super::i18n::tr;
use super::keybindings::{match_keystroke_command, WorkbenchIntent};
use super::preferences::AppSettings;
#[cfg(test)]
use super::snippets::SNIPPETS;
use super::workspace_section::WorkspaceSection;
use super::MigrationShell;
use crate::query_workbench::QueryWorkbench;

const QUICK_OPEN_LIMIT: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum QuickOpenScope {
    #[default]
    All,
    Database,
    Tables,
    Functions,
    Columns,
    Queries,
    Connections,
    Files,
    Actions,
    Text,
}

impl QuickOpenScope {
    const ALL: [Self; 10] = [
        Self::All,
        Self::Database,
        Self::Tables,
        Self::Functions,
        Self::Columns,
        Self::Queries,
        Self::Connections,
        Self::Files,
        Self::Actions,
        Self::Text,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Database => "Database",
            Self::Tables => "Tables",
            Self::Functions => "Functions",
            Self::Columns => "Columns",
            Self::Queries => "Queries",
            Self::Connections => "Connections",
            Self::Files => "Files",
            Self::Actions => "Actions",
            Self::Text => "Text",
        }
    }

    fn localized_label(self) -> String {
        match self {
            Self::All => tr("gpui.palette_scope_all"),
            Self::Database => tr("gpui.palette_scope_database"),
            Self::Tables => tr("gpui.palette_scope_tables"),
            Self::Functions => tr("gpui.palette_scope_functions"),
            Self::Columns => tr("gpui.palette_scope_columns"),
            Self::Queries => tr("gpui.palette_scope_queries"),
            Self::Connections => tr("gpui.palette_scope_connections"),
            Self::Files => tr("gpui.palette_scope_files"),
            Self::Actions => tr("gpui.palette_scope_actions"),
            Self::Text => tr("gpui.palette_scope_text"),
        }
    }

    fn step(self, reverse: bool) -> Self {
        let len = Self::ALL.len();
        let idx = Self::ALL.iter().position(|s| *s == self).unwrap_or(0);
        let next = if reverse {
            (idx + len - 1) % len
        } else {
            (idx + 1) % len
        };
        Self::ALL[next]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuickOpenKind {
    Connection,
    Table,
    View,
    Function,
    Column,
    SavedQuery,
    Tab,
    History,
    WorkspaceFile,
}

impl QuickOpenKind {
    fn matches_scope(self, scope: QuickOpenScope) -> bool {
        match scope {
            QuickOpenScope::All => true,
            QuickOpenScope::Database => matches!(self, Self::Connection | Self::Table | Self::View),
            QuickOpenScope::Tables => matches!(self, Self::Table | Self::View),
            QuickOpenScope::Functions => matches!(self, Self::Function),
            QuickOpenScope::Columns => matches!(self, Self::Column),
            QuickOpenScope::Queries => matches!(self, Self::SavedQuery | Self::Tab | Self::History),
            QuickOpenScope::Connections => matches!(self, Self::Connection),
            QuickOpenScope::Files => matches!(self, Self::WorkspaceFile),
            QuickOpenScope::Actions => false,
            QuickOpenScope::Text => matches!(self, Self::SavedQuery | Self::Tab | Self::History | Self::WorkspaceFile),
        }
    }

    fn rank_boost(self) -> u32 {
        match self {
            Self::Table | Self::View | Self::Function => 70,
            Self::Column | Self::Connection => 60,
            Self::SavedQuery | Self::Tab => 50,
            Self::WorkspaceFile => 40,
            Self::History => 30,
        }
    }

    fn exact_match_boost(self) -> u32 {
        match self {
            Self::Table | Self::View | Self::Function => 100,
            Self::Column | Self::Connection => 95,
            Self::SavedQuery | Self::Tab => 90,
            Self::WorkspaceFile => 85,
            Self::History => 60,
        }
    }

    fn icon(self) -> LucideIcon {
        match self {
            Self::Connection => LucideIcon::Database,
            Self::Table => LucideIcon::Table,
            Self::View => LucideIcon::Eye,
            Self::Function => LucideIcon::Code,
            Self::Column => LucideIcon::Columns2,
            Self::SavedQuery => LucideIcon::Bookmark,
            Self::Tab => LucideIcon::FileText,
            Self::History => LucideIcon::Clock,
            Self::WorkspaceFile => LucideIcon::FileCode,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct QuickOpenConnectionCache {
    pub(super) schema: Option<Arc<UiSchemaSummary>>,
    pub(super) saved_queries: Vec<UiSavedQuerySummary>,
    pub(super) history: Vec<UiQueryHistoryEntry>,
    pub(super) tabs: Vec<(String, String)>,
    pub(super) workspace_files: Vec<String>,
}

struct QuickOpenCandidateCacheKey {
    connections: Vec<UiConnectionSummary>,
    workspace: Option<(String, String, String, String)>,
    connection_cache: Option<QuickOpenConnectionCache>,
}

impl QuickOpenCandidateCacheKey {
    fn matches(
        &self,
        connections: &[UiConnectionSummary],
        workspace: Option<&(String, String, String, String)>,
        connection_cache: Option<&QuickOpenConnectionCache>,
    ) -> bool {
        self.connections == connections
            && self.workspace.as_ref() == workspace
            && quick_open_connection_caches_match(self.connection_cache.as_ref(), connection_cache)
    }
}

fn quick_open_connection_caches_match(
    cached: Option<&QuickOpenConnectionCache>,
    current: Option<&QuickOpenConnectionCache>,
) -> bool {
    match (cached, current) {
        (Some(cached), Some(current)) => {
            let schema_matches = match (&cached.schema, &current.schema) {
                (Some(cached), Some(current)) => Arc::ptr_eq(cached, current),
                (None, None) => true,
                _ => false,
            };
            schema_matches
                && cached.saved_queries == current.saved_queries
                && cached.history == current.history
                && cached.tabs == current.tabs
                && cached.workspace_files == current.workspace_files
        }
        (None, None) => true,
        _ => false,
    }
}

struct QuickOpenCandidateCache {
    key: QuickOpenCandidateCacheKey,
    candidates: Vec<(QuickOpenKind, PaletteEntry)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PaletteMode {
    QuickOpen { scope: QuickOpenScope },
    Commands,
}

impl Default for PaletteMode {
    fn default() -> Self {
        Self::QuickOpen {
            scope: QuickOpenScope::All,
        }
    }
}

#[derive(Clone)]
pub(super) enum PaletteAction {
    Section(WorkspaceSection),
    NewQuery,
    CloseQuery,
    ReopenQuery,
    Snippet(&'static str),
    RunQuery,
    RunScript,
    FormatQuery,
    SaveQuery,
    SaveQueryAs,
    ToggleSidebar,
    ToggleServices,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    FindInEditor,
    ToggleComment,
    ToggleBlockComment,
    Duplicate,
    MoveLineUp,
    MoveLineDown,
    GoToLine,
    Uppercase,
    Lowercase,
    FocusResults,
    OpenTablePrompt,
    OpenTable {
        schema: String,
        name: String,
    },
    OpenColumn {
        schema: String,
        table: String,
        column: String,
    },
    OpenSql(String),
    OpenWorkspaceFile(String),
    NewConnection,
    Connect(UiConnectionSummary),
    OpenSettings,
    ToggleTheme,
}

#[derive(Clone)]
pub(super) struct PaletteEntry {
    pub(super) icon: LucideIcon,
    pub(super) title: String,
    pub(super) subtitle: String,
    pub(super) preview_detail: String,
    pub(super) shortcut: Option<String>,
    pub(super) action: PaletteAction,
}

#[derive(Default)]
pub(super) struct Palette {
    pub(super) state: Option<Entity<CommandState>>,
    pub(super) mode: PaletteMode,
    pub(super) query: String,
    quick_open_candidates: Option<QuickOpenCandidateCache>,
    _shortcut: Option<Subscription>,
}

impl MigrationShell {
    pub(super) fn bind_palette_shortcut(&mut self, cx: &mut Context<Self>) {
        self.palette._shortcut = Some(cx.observe_keystrokes(|shell, event, window, cx| {
            let is_macos = cfg!(target_os = "macos");
            let overrides = cx
                .try_global::<AppSettings>()
                .map(|settings| settings.0.keybindings.clone())
                .unwrap_or_default();
            let Some(command_id) = match_keystroke_command(&event.keystroke, &overrides, is_macos) else {
                return;
            };
            shell.dispatch_shortcut_command(command_id, window, cx);
        }));
    }

    pub(super) fn dispatch_shortcut_command(&mut self, command_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.dispatch_global_shortcut(command_id, window, cx) {
            return;
        }
        if self.editor.is_some() || self.palette.state.is_some() {
            return;
        }
        let in_workspace = self.active_workspace().is_some();
        let on_query = self
            .active_workspace()
            .is_some_and(|workspace| workspace.section == WorkspaceSection::Query);
        let allowed = on_query
            || (in_workspace
                && (command_id == "table.open"
                    || command_id == "view.toggle_services"
                    || command_id.starts_with("section.")));
        if allowed {
            self.execute_command_id(command_id, window, cx);
        }
    }

    fn dispatch_global_shortcut(&mut self, command_id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match command_id {
            "palette.quick_open" | "palette.quick_open_alt" => {
                self.toggle_palette_mode(
                    PaletteMode::QuickOpen {
                        scope: QuickOpenScope::All,
                    },
                    window,
                    cx,
                );
                true
            }
            "palette.commands" => {
                self.toggle_palette_mode(PaletteMode::Commands, window, cx);
                true
            }
            "connection.new" => {
                if self.editor.is_none() && self.palette.state.is_none() {
                    self.open_new_connection(window, cx);
                }
                true
            }
            "settings.open" => {
                if self.editor.is_none() && self.palette.state.is_none() {
                    self.open_settings_surface(cx);
                }
                true
            }
            "view.zoom_in" => {
                self.zoom_in(window, cx);
                true
            }
            "view.zoom_out" => {
                self.zoom_out(window, cx);
                true
            }
            "view.zoom_reset" => {
                self.reset_zoom(window, cx);
                true
            }
            _ => false,
        }
    }

    pub(super) fn cycle_palette_scope(&mut self, reverse: bool) {
        if let PaletteMode::QuickOpen { scope } = self.palette.mode {
            self.palette.mode = PaletteMode::QuickOpen {
                scope: scope.step(reverse),
            };
        }
    }

    fn open_settings_surface(&mut self, cx: &mut Context<Self>) {
        if self.active_workspace().is_some() {
            self.show_section(WorkspaceSection::Settings, cx);
        } else {
            self.open_hub_settings(cx);
        }
    }

    fn execute_command_id(&mut self, command_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let action = match command_id {
            "view.toggle_sidebar" => PaletteAction::ToggleSidebar,
            "view.toggle_services" => PaletteAction::ToggleServices,
            "view.zoom_in" => PaletteAction::ZoomIn,
            "view.zoom_out" => PaletteAction::ZoomOut,
            "view.zoom_reset" => PaletteAction::ZoomReset,
            "editor.find" => PaletteAction::FindInEditor,
            "query.save" => PaletteAction::SaveQuery,
            "query.save_as" => PaletteAction::SaveQueryAs,
            "query.run" => PaletteAction::RunQuery,
            "query.run_all" => PaletteAction::RunScript,
            "query.format" => PaletteAction::FormatQuery,
            "query.new" => PaletteAction::NewQuery,
            "query.close" => PaletteAction::CloseQuery,
            "query.reopen" => PaletteAction::ReopenQuery,
            "table.open" => PaletteAction::OpenTablePrompt,
            "result.focus" => PaletteAction::FocusResults,
            "editor.comment" => PaletteAction::ToggleComment,
            "editor.block_comment" => PaletteAction::ToggleBlockComment,
            "editor.duplicate" | "editor.duplicate_alt" => PaletteAction::Duplicate,
            "editor.move_line_up" => PaletteAction::MoveLineUp,
            "editor.move_line_down" => PaletteAction::MoveLineDown,
            "editor.go_to_line" => PaletteAction::GoToLine,
            "editor.uppercase" => PaletteAction::Uppercase,
            "editor.lowercase" => PaletteAction::Lowercase,
            "connection.new" => PaletteAction::NewConnection,
            "settings.open" => PaletteAction::OpenSettings,
            "section.query" => PaletteAction::Section(WorkspaceSection::Query),
            "section.builder" => PaletteAction::Section(WorkspaceSection::Builder),
            "section.compare" => PaletteAction::Section(WorkspaceSection::Compare),
            "section.snapshots" => PaletteAction::Section(WorkspaceSection::Snapshots),
            "section.data" => PaletteAction::Section(WorkspaceSection::Data),
            "section.files" => PaletteAction::Section(WorkspaceSection::Files),
            "section.agent" => PaletteAction::Section(WorkspaceSection::Agent),
            "section.tasks" => PaletteAction::Section(WorkspaceSection::Tasks),
            "palette.quick_open" | "palette.quick_open_alt" => {
                self.open_palette_mode(
                    PaletteMode::QuickOpen {
                        scope: QuickOpenScope::All,
                    },
                    window,
                    cx,
                );
                return;
            }
            "palette.commands" => {
                self.open_palette_mode(PaletteMode::Commands, window, cx);
                return;
            }
            _ => return,
        };
        self.run_palette_action(action, window, cx);
    }

    fn toggle_palette_mode(&mut self, mode: PaletteMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.is_some() {
            return;
        }
        if self.palette.state.is_some() && self.palette.mode == mode {
            self.palette.state = None;
            self.palette.query.clear();
            cx.notify();
            return;
        }
        self.open_palette_mode(mode, window, cx);
    }

    pub(super) fn open_palette_mode(&mut self, mode: PaletteMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.is_some() {
            return;
        }
        self.palette.mode = mode;
        self.palette.query.clear();
        let state = cx.new(|cx| CommandState::new(window, cx));
        state.update(cx, |state, cx| state.focus(window, cx));
        self.palette.state = Some(state);
        cx.notify();
    }

    fn build_command_entries(&self, cx: &App) -> Vec<PaletteEntry> {
        let overrides = cx
            .try_global::<AppSettings>()
            .map(|settings| settings.0.keybindings.clone())
            .unwrap_or_default();
        let has_workspace = self.active_workspace().is_some();
        let mut entries = collect_catalog_command_entries(&overrides, has_workspace);
        if has_workspace {
            append_workspace_command_entries(&mut entries);
        }
        entries.push(PaletteEntry {
            icon: LucideIcon::SunMoon,
            title: "Toggle Light / Dark Theme".to_owned(),
            subtitle: "Switch between Islands Light and Islands Dark".to_owned(),
            preview_detail: "Action · Switch application color theme".to_owned(),
            shortcut: None,
            action: PaletteAction::ToggleTheme,
        });
        entries
    }

    fn build_quick_open_entries(&mut self, scope: QuickOpenScope, query: &str, cx: &App) -> Vec<PaletteEntry> {
        let workspace_inputs = self.active_workspace().map(|workspace| {
            let conn_id = workspace.connection.id.clone();
            let driver = workspace.connection.driver.clone();
            let (active_id, active_sql) = workspace.query.read(cx).active_document(cx);
            (conn_id, driver, active_id, active_sql)
        });
        let connections = self.connections.as_deref().unwrap_or_default();
        let connection_cache = workspace_inputs
            .as_ref()
            .and_then(|(conn_id, _, _, _)| self.quick_open_cache.get(conn_id));
        let rebuild = self.palette.quick_open_candidates.as_ref().is_none_or(|cached| {
            !cached
                .key
                .matches(connections, workspace_inputs.as_ref(), connection_cache)
        });
        if rebuild {
            let mut candidates = Vec::new();
            self.collect_connection_candidates(&mut candidates);
            if let Some((conn_id, driver, active_id, active_sql)) = workspace_inputs.as_ref() {
                let active_preview = collapse_whitespace(active_sql, 60);
                candidates.push((
                    QuickOpenKind::Tab,
                    PaletteEntry {
                        icon: QuickOpenKind::Tab.icon(),
                        title: active_id.clone(),
                        subtitle: if active_preview.is_empty() {
                            "Active SQL tab".to_owned()
                        } else {
                            active_preview
                        },
                        preview_detail: collapse_whitespace(active_sql, 180),
                        shortcut: None,
                        action: PaletteAction::Section(WorkspaceSection::Query),
                    },
                ));
                if let Some(cache) = self.quick_open_cache.get(conn_id) {
                    collect_cached_candidates(cache, driver, &mut candidates);
                }
            }
            let key = QuickOpenCandidateCacheKey {
                connections: connections.to_vec(),
                workspace: workspace_inputs.clone(),
                connection_cache: connection_cache.cloned(),
            };
            self.palette.quick_open_candidates = Some(QuickOpenCandidateCache { key, candidates });
        }
        let candidates = &self
            .palette
            .quick_open_candidates
            .as_ref()
            .expect("candidate cache was populated")
            .candidates;
        rank_quick_open_candidates(candidates, query, scope, QUICK_OPEN_LIMIT)
    }

    fn collect_connection_candidates(&self, out: &mut Vec<(QuickOpenKind, PaletteEntry)>) {
        for connection in self.connections.iter().flatten() {
            let detail = format!(
                "Connection · {} · {} · {}",
                connection.name, connection.driver, connection.database
            );
            out.push((
                QuickOpenKind::Connection,
                PaletteEntry {
                    icon: QuickOpenKind::Connection.icon(),
                    title: connection.name.clone(),
                    subtitle: format!("{} · {}", connection.driver, connection.database),
                    preview_detail: detail,
                    shortcut: None,
                    action: PaletteAction::Connect(connection.clone()),
                },
            ));
        }
    }

    fn run_palette_action(&mut self, action: PaletteAction, window: &mut Window, cx: &mut Context<Self>) {
        self.palette.state = None;
        self.palette.query.clear();
        if let PaletteAction::OpenTablePrompt = action {
            self.open_palette_mode(
                PaletteMode::QuickOpen {
                    scope: QuickOpenScope::Tables,
                },
                window,
                cx,
            );
            return;
        }
        self.apply_palette_action(action, window, cx);
        self.record_session_snapshot(cx);
        cx.notify();
    }

    fn apply_palette_action(&mut self, action: PaletteAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            PaletteAction::Section(section) => self.show_section(section, cx),
            PaletteAction::NewQuery => self.with_query(window, cx, |query, window, cx| query.open_sql("", window, cx)),
            PaletteAction::Snippet(sql) => {
                self.with_query(window, cx, move |query, window, cx| {
                    query.insert_snippet_template(sql, window, cx);
                });
            }
            PaletteAction::OpenSql(sql) => {
                self.with_query(window, cx, move |query, window, cx| query.open_sql(&sql, window, cx));
            }
            PaletteAction::CloseQuery => self.with_query(window, cx, QueryWorkbench::request_close_active_tab),
            PaletteAction::ReopenQuery => self.with_query(window, cx, QueryWorkbench::reopen_closed_tab),
            PaletteAction::RunQuery => self.with_query(window, cx, |query, _, cx| query.run(cx)),
            PaletteAction::RunScript => self.with_query(window, cx, |query, _, cx| query.run_script(cx)),
            PaletteAction::FormatQuery => self.with_query(window, cx, QueryWorkbench::format_active_query),
            PaletteAction::SaveQuery => self.with_query(window, cx, QueryWorkbench::save_current_query),
            PaletteAction::SaveQueryAs => self.queue_workbench_intent(WorkbenchIntent::SaveQueryAs),
            PaletteAction::ToggleSidebar => self.toggle_sidebar_intent(cx),
            PaletteAction::ToggleServices => self.services_open = !self.services_open,
            PaletteAction::ZoomIn => self.zoom_in(window, cx),
            PaletteAction::ZoomOut => self.zoom_out(window, cx),
            PaletteAction::ZoomReset => self.reset_zoom(window, cx),
            PaletteAction::FindInEditor => self.queue_workbench_intent(WorkbenchIntent::FindInEditor),
            PaletteAction::ToggleComment => self.queue_workbench_intent(WorkbenchIntent::ToggleComment),
            PaletteAction::ToggleBlockComment => self.queue_workbench_intent(WorkbenchIntent::ToggleBlockComment),
            PaletteAction::Duplicate => self.queue_workbench_intent(WorkbenchIntent::Duplicate),
            PaletteAction::MoveLineUp => self.queue_workbench_intent(WorkbenchIntent::MoveLineUp),
            PaletteAction::MoveLineDown => self.queue_workbench_intent(WorkbenchIntent::MoveLineDown),
            PaletteAction::GoToLine => self.queue_workbench_intent(WorkbenchIntent::GoToLine),
            PaletteAction::Uppercase => self.queue_workbench_intent(WorkbenchIntent::Uppercase),
            PaletteAction::Lowercase => self.queue_workbench_intent(WorkbenchIntent::Lowercase),
            PaletteAction::FocusResults => self.queue_workbench_intent(WorkbenchIntent::FocusResults),
            PaletteAction::OpenTable { schema, name } => self.open_table_from_palette((schema, name), window, cx),
            PaletteAction::OpenColumn { schema, table, column } => {
                self.open_column_from_palette(schema, table, column, window, cx);
            }
            PaletteAction::OpenWorkspaceFile(path) => {
                self.queue_workbench_intent(WorkbenchIntent::OpenWorkspaceFile(path));
                self.show_section(WorkspaceSection::Files, cx);
            }
            PaletteAction::NewConnection => self.open_new_connection(window, cx),
            PaletteAction::Connect(connection) => self.open_connection(connection, cx),
            PaletteAction::OpenSettings => self.open_settings_surface(cx),
            PaletteAction::ToggleTheme => self.toggle_theme(window, cx),
            PaletteAction::OpenTablePrompt => {}
        }
    }

    fn toggle_sidebar_intent(&mut self, cx: &mut Context<Self>) {
        if self
            .active_workspace()
            .is_some_and(|ws| ws.section == WorkspaceSection::Query)
        {
            self.toggle_active_sidebar(cx);
        }
    }

    fn active_driver(&self) -> &str {
        self.active_workspace()
            .map(|ws| ws.connection.driver.as_str())
            .unwrap_or("postgres")
    }

    fn open_table_from_palette(&mut self, target: (String, String), window: &mut Window, cx: &mut Context<Self>) {
        let (schema, name) = target;
        let sql = format_open_table_sql(self.active_driver(), &schema, &name);
        self.queue_workbench_intent(WorkbenchIntent::OpenTable {
            schema: Some(schema),
            name: Some(name),
        });
        self.with_query(window, cx, move |query, window, cx| query.open_sql(&sql, window, cx));
    }

    fn open_column_from_palette(
        &mut self,
        schema: String,
        table: String,
        column: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sql = format_open_column_sql(self.active_driver(), &schema, &table, &column);
        self.queue_workbench_intent(WorkbenchIntent::OpenColumn { schema, table, column });
        self.with_query(window, cx, move |query, window, cx| query.open_sql(&sql, window, cx));
    }

    fn with_query(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        run: impl FnOnce(&mut QueryWorkbench, &mut Window, &mut Context<QueryWorkbench>),
    ) {
        let Some(workspace) = self.active_workspace() else {
            return;
        };
        let query = workspace.query.clone();
        query.update(cx, |query, cx| {
            run(query, window, cx);
            cx.notify();
        });
        self.show_section(WorkspaceSection::Query, cx);
    }
}

#[cfg(test)]
#[path = "tests/command_palette_tests.rs"]
mod tests;
