//! Quick Open (`mod+p` / `mod+k`) and Command Palette (`mod+shift+p`) with scored ranking.

use std::sync::Arc;

use db_pro_core::application::result_export::{qualified_sql_name, quote_sql_identifier};
use db_pro_protocol::{UiConnectionSummary, UiQueryHistoryEntry, UiSavedQuerySummary, UiSchemaSummary};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    command::{Command, CommandItem, CommandState},
    kbd::Kbd,
    label::Label,
    ActiveTheme as _, Icon, IndexPath, Sizable as _,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
};

use super::i18n::tr;
use super::keybindings::{
    default_keybinding_catalog, format_chord_label, match_keystroke_command, parse_chord, resolved_shortcut,
    WorkbenchIntent,
};
use super::preferences::AppSettings;
use super::snippets::SNIPPETS;
use super::workspace_section::WorkspaceSection;
use super::MigrationShell;
use crate::query_workbench::QueryWorkbench;

const QUICK_OPEN_LIMIT: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum QuickOpenScope {
    #[default]
    All,
    Tables,
    Columns,
    Queries,
    Connections,
    Files,
}

impl QuickOpenScope {
    const ALL: [Self; 6] = [
        Self::All,
        Self::Tables,
        Self::Columns,
        Self::Queries,
        Self::Connections,
        Self::Files,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Tables => "Tables",
            Self::Columns => "Columns",
            Self::Queries => "Queries",
            Self::Connections => "Connections",
            Self::Files => "Files",
        }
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
            QuickOpenScope::Tables => matches!(self, Self::Table | Self::View | Self::Function),
            QuickOpenScope::Columns => matches!(self, Self::Column),
            QuickOpenScope::Queries => matches!(self, Self::SavedQuery | Self::Tab | Self::History),
            QuickOpenScope::Connections => matches!(self, Self::Connection),
            QuickOpenScope::Files => matches!(self, Self::WorkspaceFile),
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
    FindInEditor,
    ToggleComment,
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
    ToggleTheme,
}

#[derive(Clone)]
pub(super) struct PaletteEntry {
    pub(super) icon: LucideIcon,
    pub(super) title: String,
    pub(super) subtitle: String,
    pub(super) shortcut: Option<String>,
    pub(super) action: PaletteAction,
}

#[derive(Default)]
pub(super) struct Palette {
    pub(super) state: Option<Entity<CommandState>>,
    pub(super) mode: PaletteMode,
    pub(super) query: String,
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
        match command_id {
            "palette.quick_open" | "palette.quick_open_alt" => {
                self.toggle_palette_mode(
                    PaletteMode::QuickOpen {
                        scope: QuickOpenScope::All,
                    },
                    window,
                    cx,
                );
                return;
            }
            "palette.commands" => {
                self.toggle_palette_mode(PaletteMode::Commands, window, cx);
                return;
            }
            "connection.new" => {
                if self.editor.is_none() && self.palette.state.is_none() {
                    self.open_new_connection(window, cx);
                }
                return;
            }
            _ => {}
        }

        if self.editor.is_some() || self.palette.state.is_some() {
            return;
        }
        let on_query = self
            .active_workspace()
            .is_some_and(|workspace| workspace.section == WorkspaceSection::Query);
        let in_workspace = self.active_workspace().is_some();

        match command_id {
            "table.open" if in_workspace => {
                self.execute_command_id(command_id, window, cx);
            }
            _ if on_query => {
                self.execute_command_id(command_id, window, cx);
            }
            _ => {}
        }
    }

    fn execute_command_id(&mut self, command_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let action = match command_id {
            "view.toggle_sidebar" => PaletteAction::ToggleSidebar,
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
            "connection.new" => PaletteAction::NewConnection,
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
            subtitle: "Switch between Crisp Studio and DBX Charcoal".to_owned(),
            shortcut: None,
            action: PaletteAction::ToggleTheme,
        });
        entries
    }

    fn build_quick_open_entries(&self, scope: QuickOpenScope, query: &str, cx: &App) -> Vec<PaletteEntry> {
        let mut candidates = Vec::new();
        self.collect_connection_candidates(&mut candidates);
        if let Some(workspace) = self.active_workspace() {
            let conn_id = &workspace.connection.id;
            let driver = workspace.connection.driver.as_str();
            let (active_id, active_sql) = workspace.query.read(cx).active_document(cx);
            let active_preview = first_line_preview(&active_sql, 60);
            candidates.push((
                QuickOpenKind::Tab,
                PaletteEntry {
                    icon: QuickOpenKind::Tab.icon(),
                    title: active_id,
                    subtitle: if active_preview.is_empty() {
                        "Active SQL tab".to_owned()
                    } else {
                        active_preview
                    },
                    shortcut: None,
                    action: PaletteAction::Section(WorkspaceSection::Query),
                },
            ));
            if let Some(cache) = self.quick_open_cache.get(conn_id) {
                collect_cached_candidates(cache, driver, &mut candidates);
            }
        }
        rank_quick_open_candidates(&candidates, query, scope, QUICK_OPEN_LIMIT)
    }

    fn collect_connection_candidates(&self, out: &mut Vec<(QuickOpenKind, PaletteEntry)>) {
        for connection in self.connections.iter().flatten() {
            out.push((
                QuickOpenKind::Connection,
                PaletteEntry {
                    icon: QuickOpenKind::Connection.icon(),
                    title: connection.name.clone(),
                    subtitle: format!("{} · {}", connection.driver, connection.database),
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
            PaletteAction::SaveQuery => self.with_query(window, cx, |query, _, cx| query.save_query(cx)),
            PaletteAction::SaveQueryAs => self.queue_workbench_intent(WorkbenchIntent::SaveQueryAs),
            PaletteAction::ToggleSidebar => self.toggle_sidebar_intent(cx),
            PaletteAction::FindInEditor => self.queue_workbench_intent(WorkbenchIntent::FindInEditor),
            PaletteAction::ToggleComment => self.queue_workbench_intent(WorkbenchIntent::ToggleComment),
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

    pub(super) fn render_palette(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let command = self.build_palette_command(cx)?;
        Some(
            div()
                .id("command-palette-backdrop")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .justify_center()
                .items_start()
                .pt(px(84.))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.palette.state = None;
                    this.palette.query.clear();
                    cx.notify();
                }))
                .child(
                    div()
                        .id("command-palette")
                        .w(px(660.))
                        .bg(cx.theme().popover)
                        .border_1()
                        .border_color(cx.theme().border)
                        .rounded(cx.theme().radius_lg)
                        .shadow_lg()
                        .overflow_hidden()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(self.render_palette_header(cx))
                        .child(command),
                )
                .into_any_element(),
        )
    }

    fn build_palette_command(&self, cx: &mut Context<Self>) -> Option<Command> {
        let state = self.palette.state.as_ref()?;
        let is_quick_open = matches!(self.palette.mode, PaletteMode::QuickOpen { .. });
        let entries = match self.palette.mode {
            PaletteMode::QuickOpen { scope } => self.build_quick_open_entries(scope, &self.palette.query, cx),
            PaletteMode::Commands => self.build_command_entries(cx),
        };
        let items: Vec<CommandItem> = entries.iter().map(|entry| palette_entry_to_item(entry, cx)).collect();
        let confirm = cx.weak_entity();
        let cancel = cx.weak_entity();
        let on_query_entity = cx.weak_entity();
        let placeholder = if is_quick_open {
            tr("gpui.quick_open_placeholder")
        } else {
            tr("gpui.commands_placeholder")
        };

        Some(
            Command::new(state)
                .items(items)
                .filterable(!is_quick_open)
                .placeholder(placeholder)
                .max_h(px(380.))
                .bordered(true)
                .on_query(move |query, _, cx| {
                    let query = query.to_owned();
                    let _ = on_query_entity.update(cx, |shell, cx| {
                        if shell.palette.query != query {
                            shell.palette.query = query;
                            cx.notify();
                        }
                    });
                })
                .on_confirm(move |index: IndexPath, window, cx| {
                    let Some(entry) = entries.get(index.row).cloned() else {
                        return;
                    };
                    let _ = confirm.update(cx, |shell, cx| shell.run_palette_action(entry.action, window, cx));
                })
                .on_cancel(move |_, cx| {
                    let _ = cancel.update(cx, |shell, cx| {
                        shell.palette.state = None;
                        shell.palette.query.clear();
                        cx.notify();
                    });
                }),
        )
    }

    fn render_palette_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_quick_open = matches!(self.palette.mode, PaletteMode::QuickOpen { .. });
        let mode_tabs = div()
            .flex()
            .items_center()
            .gap_1()
            .child(mode_chip(
                "palette-mode-quick-open",
                "Quick Open",
                is_quick_open,
                cx.listener(|this, _, _, cx| {
                    this.palette.mode = PaletteMode::QuickOpen {
                        scope: QuickOpenScope::All,
                    };
                    cx.notify();
                }),
            ))
            .child(mode_chip(
                "palette-mode-commands",
                "Commands",
                !is_quick_open,
                cx.listener(|this, _, _, cx| {
                    this.palette.mode = PaletteMode::Commands;
                    cx.notify();
                }),
            ));

        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().sidebar)
            .child(div().flex().items_center().justify_between().gap_2().child(mode_tabs))
            .children(self.render_scope_chips(cx))
            .into_any_element()
    }

    fn render_scope_chips(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let PaletteMode::QuickOpen { scope } = self.palette.mode else {
            return None;
        };
        let mut scopes = div().flex().items_center().gap_1();
        for candidate in QuickOpenScope::ALL {
            let id = format!("quick-open-scope-{}", candidate.label().to_ascii_lowercase());
            scopes = scopes.child(mode_chip(
                id,
                candidate.label(),
                scope == candidate,
                cx.listener(move |this, _, _, cx| {
                    this.palette.mode = PaletteMode::QuickOpen { scope: candidate };
                    cx.notify();
                }),
            ));
        }
        Some(scopes.into_any_element())
    }
}

fn mode_chip(
    id: impl Into<gpui_kit::ElementId>,
    label: &str,
    active: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let btn = Button::new(id).xsmall().label(label.to_owned()).on_click(on_click);
    if active {
        btn.primary().into_any_element()
    } else {
        btn.ghost().into_any_element()
    }
}

fn palette_entry_to_item(entry: &PaletteEntry, cx: &App) -> CommandItem {
    let icon = entry.icon;
    let title = entry.title.clone();
    let subtitle = entry.subtitle.clone();
    let shortcut = entry.shortcut.clone();
    let is_macos = cx.platform_info().is_mac();
    let mut item = CommandItem::new().label(title.clone()).keywords([subtitle.clone()]);
    item = item.child(move |_, cx| {
        let mut row = div().flex().items_center().justify_between().gap_3().w_full().child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w(px(0.))
                .flex_1()
                .child(Icon::new(icon).small().text_color(cx.theme().muted_foreground))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w(px(0.))
                        .child(div().text_size(px(13.)).truncate().child(Label::new(title.clone())))
                        .when(!subtitle.is_empty(), |col| {
                            col.child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(Label::new(subtitle.clone()).text_color(cx.theme().muted_foreground)),
                            )
                        }),
                ),
        );
        if let Some(token) = &shortcut {
            let kbd = match parse_chord(token) {
                Some(chord) => Kbd::new(chord.to_keystroke(is_macos)),
                None => Kbd::label(format_chord_label(token, is_macos)),
            };
            row = row.child(kbd);
        }
        row
    });
    item
}

fn collect_cached_candidates(
    cache: &QuickOpenConnectionCache,
    driver: &str,
    out: &mut Vec<(QuickOpenKind, PaletteEntry)>,
) {
    if let Some(schema) = &cache.schema {
        collect_schema_candidates(schema, driver, out);
    }
    collect_query_and_file_candidates(cache, out);
}

fn collect_schema_candidates(schema: &UiSchemaSummary, driver: &str, out: &mut Vec<(QuickOpenKind, PaletteEntry)>) {
    for table in &schema.table_details {
        let qualified = format!("{}.{}", table.schema, table.name);
        out.push((
            QuickOpenKind::Table,
            PaletteEntry {
                icon: QuickOpenKind::Table.icon(),
                title: table.name.clone(),
                subtitle: format!("Table · {qualified}"),
                shortcut: None,
                action: PaletteAction::OpenTable {
                    schema: table.schema.clone(),
                    name: table.name.clone(),
                },
            },
        ));
        for col in &table.columns {
            out.push((
                QuickOpenKind::Column,
                PaletteEntry {
                    icon: QuickOpenKind::Column.icon(),
                    title: col.name.clone(),
                    subtitle: format!("Column · {qualified} ({})", col.data_type),
                    shortcut: None,
                    action: PaletteAction::OpenColumn {
                        schema: table.schema.clone(),
                        table: table.name.clone(),
                        column: col.name.clone(),
                    },
                },
            ));
        }
    }
    collect_routine_and_view_candidates(schema, driver, out);
}

fn collect_routine_and_view_candidates(
    schema: &UiSchemaSummary,
    driver: &str,
    out: &mut Vec<(QuickOpenKind, PaletteEntry)>,
) {
    for view in &schema.views {
        let sql = if view.definition.trim().is_empty() {
            format_open_table_sql(driver, &view.schema, &view.name)
        } else {
            view.definition.clone()
        };
        out.push((
            QuickOpenKind::View,
            PaletteEntry {
                icon: QuickOpenKind::View.icon(),
                title: view.name.clone(),
                subtitle: format!("View · {}.{}", view.schema, view.name),
                shortcut: None,
                action: PaletteAction::OpenSql(sql),
            },
        ));
    }
    for func in &schema.functions {
        let sql = if func.definition.trim().is_empty() {
            format!("-- Function {}.{}({})", func.schema, func.name, func.identity_arguments)
        } else {
            func.definition.clone()
        };
        out.push((
            QuickOpenKind::Function,
            PaletteEntry {
                icon: QuickOpenKind::Function.icon(),
                title: func.name.clone(),
                subtitle: format!("Function · {}.{}({})", func.schema, func.name, func.identity_arguments),
                shortcut: None,
                action: PaletteAction::OpenSql(sql),
            },
        ));
    }
}

fn collect_query_and_file_candidates(cache: &QuickOpenConnectionCache, out: &mut Vec<(QuickOpenKind, PaletteEntry)>) {
    for saved in &cache.saved_queries {
        let folder = saved.folder.as_deref().unwrap_or("Saved Queries");
        out.push((
            QuickOpenKind::SavedQuery,
            PaletteEntry {
                icon: QuickOpenKind::SavedQuery.icon(),
                title: saved.name.clone(),
                subtitle: format!("{folder} · {}", first_line_preview(&saved.sql, 56)),
                shortcut: None,
                action: PaletteAction::OpenSql(saved.sql.clone()),
            },
        ));
    }
    for (title, sql) in &cache.tabs {
        out.push((
            QuickOpenKind::Tab,
            PaletteEntry {
                icon: QuickOpenKind::Tab.icon(),
                title: title.clone(),
                subtitle: format!("Tab · {}", first_line_preview(sql, 56)),
                shortcut: None,
                action: PaletteAction::OpenSql(sql.clone()),
            },
        ));
    }
    collect_history_and_file_candidates(cache, out);
}

fn collect_history_and_file_candidates(cache: &QuickOpenConnectionCache, out: &mut Vec<(QuickOpenKind, PaletteEntry)>) {
    for entry in cache.history.iter().take(100) {
        let preview = first_line_preview(&entry.sql, 64);
        out.push((
            QuickOpenKind::History,
            PaletteEntry {
                icon: QuickOpenKind::History.icon(),
                title: if preview.is_empty() {
                    "Query history entry".to_owned()
                } else {
                    preview
                },
                subtitle: format!("History · {} ms", entry.duration_ms),
                shortcut: None,
                action: PaletteAction::OpenSql(entry.sql.clone()),
            },
        ));
    }
    for path in &cache.workspace_files {
        out.push((
            QuickOpenKind::WorkspaceFile,
            PaletteEntry {
                icon: QuickOpenKind::WorkspaceFile.icon(),
                title: path.rsplit('/').next().unwrap_or(path).to_owned(),
                subtitle: format!("File · {path}"),
                shortcut: None,
                action: PaletteAction::OpenWorkspaceFile(path.clone()),
            },
        ));
    }
}

fn collect_catalog_command_entries(
    overrides: &std::collections::BTreeMap<String, String>,
    has_workspace: bool,
) -> Vec<PaletteEntry> {
    default_keybinding_catalog()
        .iter()
        .filter(|cmd| {
            (!cmd.workspace_only || has_workspace)
                && !matches!(
                    cmd.id,
                    "palette.quick_open" | "palette.commands" | "palette.quick_open_alt"
                )
        })
        .map(|cmd| PaletteEntry {
            icon: command_icon(cmd.id),
            title: cmd.title.to_owned(),
            subtitle: cmd.id.to_owned(),
            shortcut: Some(resolved_shortcut(overrides, cmd.id)),
            action: command_action_for_id(cmd.id),
        })
        .collect()
}

fn append_workspace_command_entries(entries: &mut Vec<PaletteEntry>) {
    entries.push(PaletteEntry {
        icon: LucideIcon::X,
        title: "Close Query Tab".to_owned(),
        subtitle: "query.close".to_owned(),
        shortcut: Some("mod+w".to_owned()),
        action: PaletteAction::CloseQuery,
    });
    entries.push(PaletteEntry {
        icon: LucideIcon::RotateCcw,
        title: "Reopen Closed Tab".to_owned(),
        subtitle: "query.reopen".to_owned(),
        shortcut: Some("mod+shift+t".to_owned()),
        action: PaletteAction::ReopenQuery,
    });
    for (name, sql) in SNIPPETS {
        entries.push(PaletteEntry {
            icon: LucideIcon::FileCode,
            title: format!("Snippet: {name}"),
            subtitle: "Insert SQL snippet with tab stops".to_owned(),
            shortcut: None,
            action: PaletteAction::Snippet(sql),
        });
    }
    for section in WorkspaceSection::ALL {
        entries.push(PaletteEntry {
            icon: LucideIcon::Compass,
            title: format!("Go to {}", section.label()),
            subtitle: "Switch workspace view".to_owned(),
            shortcut: None,
            action: PaletteAction::Section(section),
        });
    }
}

pub(super) fn format_open_table_sql(driver: &str, schema: &str, name: &str) -> String {
    let target = qualified_sql_name(driver, schema, name);
    format!("SELECT * FROM {target} LIMIT 100;")
}

pub(super) fn format_open_column_sql(driver: &str, schema: &str, table: &str, column: &str) -> String {
    let target = qualified_sql_name(driver, schema, table);
    let col = quote_sql_identifier(driver, column);
    format!("SELECT {col} FROM {target} LIMIT 100;")
}

pub(crate) fn score_quick_open(query: &str, title: &str, subtitle: &str, kind: QuickOpenKind) -> Option<u32> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Some(1_000 + kind.rank_boost());
    }
    let title_l = title.to_ascii_lowercase();
    let subtitle_l = subtitle.to_ascii_lowercase();
    let base_score = if title_l == q {
        50_000 + kind.exact_match_boost()
    } else if title_l.starts_with(&q) {
        40_000 + kind.rank_boost()
    } else if title_l.contains(&q) {
        30_000 + kind.rank_boost()
    } else if subtitle_l.contains(&q) {
        20_000 + kind.rank_boost()
    } else {
        return None;
    };
    let brevity = 1_000u32.saturating_sub(title.len() as u32);
    Some(base_score + brevity)
}

pub(super) fn rank_quick_open_candidates(
    entries: &[(QuickOpenKind, PaletteEntry)],
    query: &str,
    scope: QuickOpenScope,
    limit: usize,
) -> Vec<PaletteEntry> {
    let mut scored: Vec<(u32, &PaletteEntry)> = entries
        .iter()
        .filter(|(kind, _)| kind.matches_scope(scope))
        .filter_map(|(kind, entry)| {
            score_quick_open(query, &entry.title, &entry.subtitle, *kind).map(|score| (score, entry))
        })
        .collect();
    scored.sort_by(|(a_score, a_item), (b_score, b_item)| {
        b_score
            .cmp(a_score)
            .then_with(|| {
                a_item
                    .title
                    .to_ascii_lowercase()
                    .cmp(&b_item.title.to_ascii_lowercase())
            })
            .then_with(|| {
                a_item
                    .subtitle
                    .to_ascii_lowercase()
                    .cmp(&b_item.subtitle.to_ascii_lowercase())
            })
    });
    scored.into_iter().take(limit).map(|(_, entry)| entry.clone()).collect()
}

fn first_line_preview(sql: &str, max_chars: usize) -> String {
    let line = sql.lines().find(|line| !line.trim().is_empty()).unwrap_or("").trim();
    let mut chars = line.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

fn command_icon(command_id: &str) -> LucideIcon {
    match command_id {
        "view.toggle_sidebar" => LucideIcon::PanelLeft,
        "editor.find" => LucideIcon::Search,
        "query.save" | "query.save_as" => LucideIcon::Save,
        "query.run" | "query.run_all" => LucideIcon::Play,
        "query.format" => LucideIcon::Sparkles,
        "connection.new" => LucideIcon::Plug,
        "query.new" => LucideIcon::Plus,
        "table.open" => LucideIcon::Table,
        "result.focus" => LucideIcon::Rows3,
        "editor.comment" => LucideIcon::MessageSquareCode,
        _ => LucideIcon::Command,
    }
}

fn command_action_for_id(command_id: &str) -> PaletteAction {
    match command_id {
        "view.toggle_sidebar" => PaletteAction::ToggleSidebar,
        "editor.find" => PaletteAction::FindInEditor,
        "query.save" => PaletteAction::SaveQuery,
        "query.save_as" => PaletteAction::SaveQueryAs,
        "query.run" => PaletteAction::RunQuery,
        "query.run_all" => PaletteAction::RunScript,
        "query.format" => PaletteAction::FormatQuery,
        "connection.new" => PaletteAction::NewConnection,
        "query.new" => PaletteAction::NewQuery,
        "table.open" => PaletteAction::OpenTablePrompt,
        "result.focus" => PaletteAction::FocusResults,
        "editor.comment" => PaletteAction::ToggleComment,
        _ => PaletteAction::ToggleTheme,
    }
}

#[cfg(test)]
#[path = "tests/command_palette_tests.rs"]
mod tests;
