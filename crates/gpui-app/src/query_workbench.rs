use std::collections::{HashMap, HashSet};

use db_pro_core::domain::{
    connection::DriverType,
    history::QuerySource,
    query::QueryParam,
    safety::{
        classify_script_safety_for_driver, effective_statement_keyword, split_statements_for_driver,
        statement_range_at_byte_offset, StatementSafety,
    },
    transaction_control::transaction_control,
};
use db_pro_protocol::{
    RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent, UiQueryFolderSummary, UiSavedQuerySummary,
};
use gpui_kit::{
    component::{
        input::InputState,
        resizable::{ResizablePanelEvent, ResizableState},
    },
    px, App, AppContext as _, Context, Entity, EventEmitter, Subscription, Window,
};

use crate::app::{keybindings::WorkbenchIntent, notifications::FeedbackLevel, session_restore::SavedQueryTab};

mod cell_inspector_view;
mod comment;
mod completion;
mod document;
mod editor_actions;
mod execution_events;
mod explain_view;
pub(crate) mod export;
mod export_panel;
mod export_panel_view;
mod export_path;
mod export_rows;
mod export_run;
mod extras;
mod fetch;
mod formatting;
mod highlighter;
mod history;
mod keyboard;
mod library_layout;
mod lifecycle;
mod output_panel;
mod parameter_memory;
mod parameters;
mod parameters_view;
mod prediction;
mod query_failure;
mod query_origin;
mod query_toolbar;
mod recovery;
mod result_budget;
mod result_chart;
mod result_pager;
mod result_sort;
mod result_state;
mod results_view;
mod routine_debug;
mod routine_run;
mod routine_run_model;
mod routines_browser;
mod routines_browser_model;
mod row_filter;
mod row_filter_lexer;
mod row_filter_list;
mod row_filter_suggest;
mod row_selection;
mod run_state;
mod saved_queries;
mod schema;
mod schema_diagram_view;
mod schema_overview_view;
mod schema_view;
mod shell_surface;
mod sidebar_destroy;
mod sidebar_destroy_model;
mod sidebar_filter;
mod sidebar_filter_view;
#[cfg(test)]
#[path = "query_workbench/tests/sidebar_fixture.rs"]
mod sidebar_fixture;
mod sidebar_menu;
mod sidebar_menu_model;
mod sidebar_model;
mod sidebar_nav;
mod sidebar_objects;
mod sidebar_peek;
mod sidebar_pins;
mod sidebar_rows;
mod sidebar_selection;
mod sidebar_toolbar;
mod sidebar_vgroups;
mod sidebar_view;
mod snippet_session;
mod sql_editor_features;
mod sql_file;
mod sql_file_actions;
mod statement_lens;
mod statement_sections;
mod tab_state;
mod table_columns;
mod table_data_cells;
mod table_data_ddl_view;
mod table_data_edit;
mod table_data_edit_actions;
mod table_data_edit_view;
mod table_data_filter;
mod table_data_filter_view;
mod table_data_footer;
mod table_data_grid;
mod table_data_preview;
mod table_data_preview_keys;
mod table_data_preview_view;
mod table_data_profile_view;
mod table_data_record_view;
mod table_data_structure_view;
mod table_data_table;
mod table_data_toolbar;
mod table_ddl;
mod table_ddl_summary;
mod table_ddl_summary_view;
mod table_discard_dialog;
mod table_fill;
mod table_grid_menu;
mod table_inspector_view;
mod table_links;
mod table_matview_refresh;
mod table_matview_refresh_view;
mod table_pages;
mod table_properties;
mod table_review_actions;
mod table_row_panel;
mod table_row_panel_view;
mod table_tabs;
mod table_view_definition;
mod table_view_definition_view;
mod tabs;
mod tabs_view;
mod view;
use parameter_memory::ParameterMemory;
use parameters::QueryParameters;
use query_origin::QueryOrigin;
use schema::QuerySchema;
pub(crate) use shell_surface::{LibraryPanel, WorkbenchSurface};
use sql_editor_features::{SqlDefinitionProvider, SqlHoverProvider};
pub(crate) use tab_state::register_sql_editor_languages;
use tab_state::QueryTab;
pub(crate) use table_data_cells::register_table_cell_keys;

const DEFAULT_SIDEBAR_WIDTH: f32 = 268.;

#[derive(Clone)]
struct PendingQuery {
    sql: String,
    origin: QueryOrigin,
    params: Vec<QueryParam>,
    schema: Option<String>,
}

/// Requests the workbench makes of the surrounding shell.
#[allow(dead_code)]
pub(crate) enum WorkbenchEvent {
    /// Open the Agent section with this prompt.
    AskAgent(String),
    /// Persist pinned sidebar tables for a connection.
    SavePinnedTables { connection_id: String, tables: Vec<String> },
    /// Persist sidebar include/exclude table name filters for a connection.
    SaveTableFilters {
        connection_id: String,
        filter: db_pro_core::domain::history::SidebarTableNameFilter,
    },
    /// Persist sidebar virtual groups for a connection.
    SaveVirtualGroups {
        connection_id: String,
        config: db_pro_core::domain::history::SidebarVirtualGroupConfig,
    },
    /// Persist global sidebar display preferences (density, info mode, hidden prefixes).
    SaveSidebarPreferences(db_pro_core::domain::history::SidebarPreferences),
    /// Open Data Sources & Drivers properties for the active connection.
    OpenConnectionProperties,
    /// Open Data Sources & Drivers to create a new data source.
    NewDataSource,
    /// Open Data Sources & Drivers pre-filled from clipboard URL.
    NewDataSourceFromClipboard,
    /// Disconnect / close the active workspace.
    DisconnectWorkspace,
    /// Switch the active workspace section.
    SwitchSection(crate::app::workspace_section::WorkspaceSection),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OutputTab {
    Results,
    Plan,
    Messages,
    Errors,
}

/// `2 staged · Not submitted · Row 3, Col 4 (status)`
fn table_status_summary(preview: &table_data_preview::TableDataPreview) -> String {
    if preview.mode == table_data_preview::TablePreviewMode::Ddl {
        return format!("{}.{} · DDL · Read-only", preview.schema, preview.table);
    }
    let mut parts = Vec::new();
    let staged = preview.edit.staged_count();
    if preview.edit.conflict().is_some() {
        parts.push("1 conflict · Submit disabled".to_owned());
    }
    if staged > 0 {
        parts.push(format!("{staged} staged · Not submitted"));
    }
    let checked = preview.selection.checked().len();
    if checked > 0 {
        parts.push(format!("{checked} row{} ticked", if checked == 1 { "" } else { "s" }));
    }
    if preview.edit.has_open_draft() {
        parts.push("Editing".to_owned());
    }
    let focused = preview.edit.selected_cell().and_then(|(row, column)| {
        let name = &preview.result.as_ref()?.columns.get(column)?.name;
        let position = preview.visible_columns().iter().position(|shown| *shown == column)?;
        let row = preview.offset + row as u64 + 1;
        Some(format!("Row {row}, Col {} ({name})", position + 1))
    });
    parts.push(focused.unwrap_or_else(|| format!("{}.{}", preview.schema, preview.table)));
    parts.join(" · ")
}

impl EventEmitter<WorkbenchEvent> for QueryWorkbench {}

pub(crate) struct QueryWorkbench {
    bridge: TaskBridgeSender,
    connection: UiConnectionSummary,
    auto_commit: bool,
    tabs: Vec<QueryTab>,
    active_tab_index: usize,
    close_confirmation: Option<String>,
    pending_close_ids: Vec<String>,
    rename_tab_id: Option<String>,
    saved_query_name: Entity<InputState>,
    rename_query_name: Entity<InputState>,
    new_query_folder_name: Entity<InputState>,
    saved_queries: Option<Vec<UiSavedQuerySummary>>,
    saved_queries_expanded: bool,
    saved_queries_request: Option<RequestId>,
    query_folders: Option<Vec<UiQueryFolderSummary>>,
    query_folders_request: Option<RequestId>,
    create_query_folder_request: Option<RequestId>,
    pending_query_folder_name: Option<String>,
    delete_query_folder_request: Option<RequestId>,
    delete_query_folder_confirmation: Option<UiQueryFolderSummary>,
    create_query_folder_visible: bool,
    selected_saved_query_folder: Option<String>,
    save_query_request: Option<RequestId>,
    saving_query_snapshot: Option<(String, String)>,
    move_saved_query_request: Option<RequestId>,
    moving_saved_query: Option<UiSavedQuerySummary>,
    rename_saved_query_request: Option<RequestId>,
    delete_saved_query_request: Option<RequestId>,
    rename_saved_query_id: Option<String>,
    parameter_memory: ParameterMemory,
    saved_tab_to_link: Option<(String, String)>,
    delete_saved_query_confirmation: Option<UiSavedQuerySummary>,
    saved_queries_error: Option<String>,
    history: history::QueryHistory,
    table_preview: Option<table_data_preview::TableDataPreview>,
    /// Open tables that are not on screen; see `table_tabs`.
    parked_previews: Vec<table_data_preview::TableDataPreview>,
    /// Left-to-right order of every open table tab (visible and parked).
    table_tab_order: Vec<table_tabs::TableTabKey>,
    ddl_summary_hidden: bool,
    table_inspector_open: bool,
    table_discard_dialog: Option<table_discard_dialog::TableDiscardDialog>,
    show_schema_overview: bool,
    schema_overview_filter: Entity<InputState>,
    sidebar: sidebar_view::SchemaSidebar,
    sidebar_collapsed: bool,
    sidebar_width: f32,
    sidebar_resizable: Entity<ResizableState>,
    _sidebar_resize_sub: Subscription,
    routine_debug: routine_debug::RoutineDebug,
    /// Text of recently closed tabs, newest last.
    closed_tabs: Vec<String>,
    chart: result_chart::ResultChart,
    prediction: prediction::SqlPrediction,
    /// The person allowed sending table details to the AI provider.
    table_fill_allowed: bool,
    extras: extras::Extras,
    explain_mode: explain_view::ExplainViewMode,
    elapsed_ticker: Option<gpui_kit::Task<()>>,
    value_inspector: Option<cell_inspector_view::ValueInspectorState>,
    record_inspector_row: Option<usize>,
    export_panel: Option<export_panel::ExportPanel>,
    export_run: Option<export_run::ExportRun>,
    save_as_open: bool,
    lint_popover_open: bool,
    pending_notifications: Vec<(FeedbackLevel, String, String)>,
    last_observed_outcomes: HashMap<String, String>,
    schema_diagram_focus: Option<(String, String)>,
    schema_diagram_zoom: f32,
    schema_diagram_pan: schema_diagram_view::pan::DiagramPan,
    schema_diagram_nodes: schema_diagram_view::node_drag::DiagramNodeLayout,
    schema_diagram_layout_load_request: Option<(RequestId, (String, String))>,
    schema_diagram_layout_save_request: Option<RequestId>,
    schema_diagram_error: Option<String>,
    schema_diagram_show_minimap: bool,
    schema_diagram_expanded_tables: HashSet<String>,
    schema_diagram_filter: Entity<InputState>,
    schema_diagram_list_tab: schema_diagram_view::structured_list::StructuredListTab,
    schema_diagram_selected_edge: Option<usize>,
    schema_diagram_show_list: bool,
    go_to_line_input: Option<Entity<InputState>>,
    go_to_line_error: Option<String>,
    _go_to_line_subscription: Option<Subscription>,
    pub(super) session_lost: Option<recovery::LostSession>,
    /// Bytes one tab may keep for result rows; `None` sets no limit.
    pub(crate) result_memory_budget: Option<usize>,
}

impl QueryWorkbench {
    pub(crate) fn new(
        bridge: TaskBridgeSender,
        connection: UiConnectionSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut first_tab = QueryTab::new("query-1".to_owned(), "Query 1".to_owned(), "SELECT 1;", window, cx);
        first_tab.set_driver(&connection.driver, cx);
        let sidebar_resizable = cx.new(|_| ResizableState::default());
        let sidebar_resize_sub = cx.subscribe(&sidebar_resizable, |this, state, event: &ResizablePanelEvent, cx| {
            if matches!(event, ResizablePanelEvent::Resized) {
                if let Some(first) = state.read(cx).sizes().first() {
                    let width = f32::from(*first);
                    if (250.0..=460.0).contains(&width) {
                        this.sidebar_width = width;
                    }
                }
            }
        });
        let sidebar = sidebar_view::SchemaSidebar::new(&connection.id, cx);
        let mut workbench = Self {
            bridge,
            connection,
            auto_commit: true,
            tabs: vec![first_tab],
            active_tab_index: 0,
            close_confirmation: None,
            pending_close_ids: Vec::new(),
            rename_tab_id: None,
            saved_query_name: cx.new(|cx| InputState::new(window, cx).placeholder("Name this query")),
            rename_query_name: cx.new(|cx| InputState::new(window, cx).placeholder("Saved query name")),
            new_query_folder_name: cx.new(|cx| InputState::new(window, cx).placeholder("Folder name")),
            saved_queries: None,
            saved_queries_expanded: false,
            saved_queries_request: None,
            query_folders: None,
            query_folders_request: None,
            create_query_folder_request: None,
            pending_query_folder_name: None,
            delete_query_folder_request: None,
            delete_query_folder_confirmation: None,
            create_query_folder_visible: false,
            selected_saved_query_folder: None,
            save_query_request: None,
            saving_query_snapshot: None,
            move_saved_query_request: None,
            moving_saved_query: None,
            rename_saved_query_request: None,
            delete_saved_query_request: None,
            rename_saved_query_id: None,
            parameter_memory: ParameterMemory::default(),
            saved_tab_to_link: None,
            delete_saved_query_confirmation: None,
            saved_queries_error: None,
            history: history::QueryHistory::new(window, cx),
            table_preview: None,
            parked_previews: Vec::new(),
            table_tab_order: Vec::new(),
            ddl_summary_hidden: false,
            table_inspector_open: true,
            table_discard_dialog: None,
            show_schema_overview: false,
            sidebar,
            sidebar_collapsed: false,
            sidebar_width: DEFAULT_SIDEBAR_WIDTH,
            sidebar_resizable,
            _sidebar_resize_sub: sidebar_resize_sub,
            routine_debug: routine_debug::RoutineDebug::default(),
            closed_tabs: Vec::new(),
            chart: result_chart::ResultChart::default(),
            prediction: prediction::SqlPrediction::default(),
            table_fill_allowed: false,
            extras: extras::Extras::default(),
            explain_mode: explain_view::ExplainViewMode::Tree,
            elapsed_ticker: None,
            value_inspector: None,
            record_inspector_row: None,
            export_panel: None,
            export_run: None,
            save_as_open: false,
            lint_popover_open: false,
            pending_notifications: Vec::new(),
            last_observed_outcomes: HashMap::new(),
            schema_overview_filter: cx
                .new(|cx| InputState::new(window, cx).placeholder("Search tables by schema or name")),
            schema_diagram_focus: None,
            schema_diagram_zoom: 1.0,
            schema_diagram_pan: schema_diagram_view::pan::DiagramPan::default(),
            schema_diagram_nodes: schema_diagram_view::node_drag::DiagramNodeLayout::default(),
            schema_diagram_layout_load_request: None,
            schema_diagram_layout_save_request: None,
            schema_diagram_error: None,
            schema_diagram_show_minimap: true,
            schema_diagram_expanded_tables: HashSet::new(),
            schema_diagram_filter: cx.new(|cx| InputState::new(window, cx).placeholder("Filter entities or keys…")),
            schema_diagram_list_tab: schema_diagram_view::structured_list::StructuredListTab::Relationships,
            schema_diagram_selected_edge: None,
            schema_diagram_show_list: true,
            go_to_line_input: None,
            go_to_line_error: None,
            _go_to_line_subscription: None,
            session_lost: None,
            result_memory_budget: None,
        };
        if workbench.connection.driver != "MongoDB" {
            workbench.reload_saved_queries();
            workbench.reload_query_folders();
            workbench.reload_query_history();
            let bridge = workbench.bridge.clone();
            let connection = workbench.connection.clone();
            workbench.active_tab_mut().query_schema.load(&bridge, &connection);
        }
        workbench
    }

    pub(crate) fn on_event(&mut self, event: &UiEvent) -> bool {
        if self.on_prediction_event(event) {
            return true;
        }
        if self.on_routine_debug_event(event) {
            return true;
        }
        if self.on_destroy_event(event) {
            return true;
        }
        if self.on_routine_run_event(event) {
            return true;
        }
        if self.on_extras_event(event) {
            return true;
        }
        if self.on_export_event(event) {
            return true;
        }
        if self.on_schema_diagram_layout_event(event) {
            return true;
        }
        if self.on_table_preview_event(event) {
            return true;
        }
        if self.tabs.iter_mut().any(|tab| tab.query_schema.on_event(event)) {
            self.forget_shifted_cursor(event);
            if matches!(event, UiEvent::SchemaLoaded { .. }) {
                self.on_schema_replaced();
            }
            return true;
        }
        if self.on_saved_query_event(event) {
            return true;
        }
        if self.on_query_history_event(event) {
            return true;
        }
        if self.on_recovery_event(event) {
            return true;
        }
        self.on_execution_event(event)
    }

    /// Runs the selection, or the statement under the cursor (DBeaver Ctrl+Enter).
    pub(crate) fn run(&mut self, cx: &App) {
        // The shortcut must not run the editor hidden behind the history.
        if self.shows_history() {
            return;
        }
        match self.origin_at_cursor(cx) {
            Ok(origin) => self.run_sql_text(origin, cx),
            Err(message) => {
                let tab = self.active_tab_mut();
                tab.error = Some(message.to_owned());
                tab.status = "Query not run".to_owned();
            }
        }
    }

    /// The selection, else the statement under the cursor; an empty buffer yields empty SQL.
    fn origin_at_cursor(&self, cx: &App) -> Result<QueryOrigin, &'static str> {
        let editor = self.active_tab().editor.read(cx);
        let buffer = editor.value().to_string();
        let selection = editor.selected_range();
        let range = if !selection.is_empty() {
            selection
        } else if let Some(range) = self.statement_at(&buffer, selection.start) {
            range
        } else if buffer.trim().is_empty() {
            0..buffer.len()
        } else if let Some(section) = self.section_under_comment(&buffer, selection.start) {
            section.range
        } else {
            return Err("The cursor is in a comment; place it on a statement.");
        };
        Ok(self.origin_of(&buffer, range))
    }

    /// The statement whose heading comment holds `offset`; the editor frames both as one.
    fn section_under_comment(&self, buffer: &str, offset: usize) -> Option<statement_sections::StatementSection> {
        let row = buffer.get(..offset)?.matches('\n').count();
        statement_sections::statement_sections(buffer, driver_type(&self.connection.driver))
            .into_iter()
            .find(|section| section.rows.contains(&row) && offset < section.range.start)
    }

    fn origin_of(&self, buffer: &str, range: std::ops::Range<usize>) -> QueryOrigin {
        let sections = statement_sections::statement_sections(buffer, driver_type(&self.connection.driver));
        QueryOrigin::from_buffer(buffer, range).with_targets(&sections)
    }

    pub(crate) fn run_script(&mut self, cx: &App) {
        if self.shows_history() {
            return;
        }
        let buffer = self.active_tab().editor.read(cx).value().to_string();
        let origin = self.origin_of(&buffer, 0..buffer.len()).as_script();
        self.run_sql_text(origin, cx);
    }

    /// Runs one statement of the script, wherever the cursor is.
    fn run_section(&mut self, section: &statement_sections::StatementSection, cx: &App) {
        let buffer = self.active_tab().editor.read(cx).value().to_string();
        if buffer.get(section.range.clone()) != Some(section.text()) {
            return;
        }
        let origin = self.origin_of(&buffer, section.range.clone());
        self.run_sql_text(origin, cx);
    }

    /// Statement range around `offset`; non-SQL drivers run the whole buffer.
    fn statement_at(&self, buffer: &str, offset: usize) -> Option<std::ops::Range<usize>> {
        match driver_type(&self.connection.driver) {
            Some(driver) if driver != DriverType::MongoDb => statement_range_at_byte_offset(buffer, driver, offset),
            _ => (!buffer.trim().is_empty()).then_some(0..buffer.len()),
        }
    }

    pub(super) fn run_script_tab(&mut self, id: &str, cx: &App) {
        let Some(index) = self.tab_index(id) else {
            return;
        };
        let previous_index = self.active_tab_index;
        self.active_tab_index = index;
        self.run_script(cx);
        self.active_tab_index = previous_index;
    }

    fn run_sql_text(&mut self, origin: QueryOrigin, cx: &App) {
        let tab = self.active_tab_mut();
        tab.pending_editor_jump = None;
        tab.clear_diagnostic_pending = true;
        if !self.check_run_guards() {
            return;
        }
        if origin.sql.is_empty() {
            let tab = self.active_tab_mut();
            tab.error = Some("Enter SQL before running the query.".to_owned());
            tab.status = "Query not run".to_owned();
            return;
        }
        let driver = match driver_type(&self.connection.driver) {
            Some(driver) => driver,
            None => {
                self.active_tab_mut().error = Some(format!("Unsupported database engine: {}", self.connection.driver));
                return;
            }
        };
        let query = match self
            .active_tab()
            .query_parameters
            .prepare(origin, &self.connection.driver, driver)
        {
            Ok(query) => query,
            Err(error) => {
                let tab = self.active_tab_mut();
                tab.error = Some(error);
                tab.status = "Query not run".to_owned();
                return;
            }
        };
        let mut query = query;
        query.schema = self.active_tab().query_schema.selected(cx);
        if let Some(message) = script_bind_error(query.origin.is_script, query.params.len()) {
            let tab = self.active_tab_mut();
            tab.error = Some(message.to_owned());
            tab.status = "Query not run".to_owned();
            return;
        }
        if classify_script_safety_for_driver(&query.origin.sql, driver) == Some(StatementSafety::Destructive) {
            let tab = self.active_tab_mut();
            tab.destructive_confirmation = Some(query);
            tab.error = None;
            return;
        }
        self.dispatch_or_begin_manual(query, driver);
    }

    fn dispatch_or_begin_manual(&mut self, query: PendingQuery, driver: DriverType) {
        self.remember_run_parameters();
        let begins_manual_transaction = !self.auto_commit
            && !self.active_tab().in_transaction
            && supports_manual_transactions(driver)
            && split_statements_for_driver(&query.sql, driver).iter().any(|statement| {
                effective_statement_keyword(statement, driver)
                    .is_some_and(|verb| matches!(verb.as_str(), "INSERT" | "UPDATE" | "DELETE" | "MERGE" | "REPLACE"))
            });
        if begins_manual_transaction {
            let schema = query.schema.clone();
            self.active_tab_mut().pending_manual_query = Some(query);
            let begin_sql = match driver {
                DriverType::SqlServer => "BEGIN TRANSACTION",
                DriverType::Mysql => "START TRANSACTION",
                _ => "BEGIN",
            };
            self.dispatch(PendingQuery {
                sql: begin_sql.to_owned(),
                origin: QueryOrigin::from_buffer(begin_sql, 0..begin_sql.len()),
                params: Vec::new(),
                schema,
            });
        } else {
            self.dispatch(query);
        }
    }

    fn dispatch(&mut self, query: PendingQuery) {
        let request_id = self.bridge.next_request_id();
        let driver = driver_type(&self.connection.driver);
        let statement_sql = driver.map_or_else(Vec::new, |driver| split_statements_for_driver(&query.sql, driver));
        let running_sql = query.sql.clone();
        let is_script = query.origin.is_script;
        let fetchable = driver.is_some_and(|driver| fetch::is_fetchable(&query.sql, driver, is_script));
        let max_rows = fetchable.then_some(self.active_tab().query_row_limit).flatten();
        let fetchable_query = fetchable.then(|| query.clone());
        let transaction = driver_type(&self.connection.driver)
            .map(|driver| {
                split_statements_for_driver(&query.sql, driver)
                    .into_iter()
                    .enumerate()
                    .filter_map(|(index, statement)| transaction_control(&statement).map(|control| (index, control)))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let session_id = Some(self.active_tab().id.clone());
        let command = if is_script {
            UiCommand::RunQueryMulti {
                request_id,
                connection_id: self.connection.id.clone(),
                sql: query.sql,
                schema: query.schema,
                session_id: session_id.clone(),
                source: QuerySource::Editor,
            }
        } else {
            UiCommand::RunQuery {
                request_id,
                connection_id: self.connection.id.clone(),
                sql: query.sql,
                params: query.params,
                max_rows,
                schema: query.schema,
                session_id,
                source: QuerySource::Editor,
            }
        };
        match self.bridge.send(command) {
            Ok(()) => {
                self.clear_output();
                self.log_run_started(&query.origin);
                let tab = self.active_tab_mut();
                tab.begin_section_runs(&query.origin);
                tab.running_request = Some(request_id);
                tab.running_text_version = Some(tab.text_version);
                tab.running_query_origin = Some(query.origin);
                tab.running_sql = running_sql;
                tab.running_started_at = Some(std::time::Instant::now());
                tab.statement_sql = statement_sql;
                tab.last_run_was_script = is_script || tab.statement_sql.len() > 1;
                tab.fetchable_query = fetchable_query;
                tab.fetch_page_size = fetchable.then_some(max_rows).flatten();
                tab.query_result_truncated = false;
                tab.pending_fetch_all = false;
                tab.pending_transaction = (!transaction.is_empty()).then_some((request_id, transaction));
                tab.error = None;
                tab.status = "Running…".to_owned();
            }
            Err(_) => {
                let tab = self.active_tab_mut();
                tab.settle_transaction(request_id, None, false);
                tab.pending_manual_query = None;
                tab.error = Some("Runtime command channel is closed".to_owned());
                tab.status = "Query not started".to_owned();
            }
        }
    }

    pub(super) fn run_transaction_control(&mut self, control: &str) {
        if self.active_tab().running_request.is_some() || !self.active_tab().in_transaction {
            return;
        }
        let sql = control.to_owned();
        let origin = QueryOrigin::from_buffer(&sql, 0..sql.len());
        let schema = None;
        self.dispatch(PendingQuery {
            sql,
            origin,
            params: Vec::new(),
            schema,
        });
    }

    fn clear_output(&mut self) {
        let tab = self.active_tab_mut();
        tab.output = None;
        tab.failure = None;
        tab.pending_result_page = None;
        tab.output_request = None;
        tab.result_table = None;
        tab.result_table_key = None;
        tab.result_table_sub = None;
        tab.query_result_truncated = false;
        tab.fetchable_query = None;
        tab.fetch_page_size = None;
        tab.pending_fetch_all = false;
        tab.selected_cell = None;
        if tab.selected_pinned_result.is_none() {
            tab.selected_pinned_result = tab
                .pinned_results
                .first()
                .map(|pin| (pin.request_id, pin.statement_index));
        }
        self.record_inspector_row = None;
    }

    fn confirm_destructive(&mut self) {
        if !self.check_run_guards() {
            return;
        }
        if let Some(query) = self.active_tab_mut().destructive_confirmation.take() {
            if let Some(driver) = driver_type(&self.connection.driver) {
                self.dispatch_or_begin_manual(query, driver);
            }
        }
    }

    fn check_run_guards(&mut self) -> bool {
        if self.active_tab().running_request.is_some() {
            return false;
        }
        if let Some(message) = self.recovery_run_blocker() {
            let tab = self.active_tab_mut();
            tab.error = Some(message.to_owned());
            tab.status = "Query not run".to_owned();
            return false;
        }
        if self.tabs.iter().enumerate().any(|(index, tab)| {
            index != self.active_tab_index && (tab.in_transaction || tab.pending_transaction.is_some())
        }) {
            let tab = self.active_tab_mut();
            tab.error = Some("Another query tab owns an open or pending transaction on this connection.".to_owned());
            tab.status = "Query not run".to_owned();
            return false;
        }
        true
    }

    fn cancel(&mut self) {
        let tab = self.active_tab();
        let explain = tab.plan.as_ref().and_then(|plan| plan.request);
        let Some(request_id) = tab.running_request.or(explain) else {
            return;
        };
        if self.bridge.send(UiCommand::CancelQuery { request_id }).is_err() {
            self.active_tab_mut().error = Some("Could not send the cancellation request.".to_owned());
        } else {
            self.active_tab_mut().status = "Cancelling…".to_owned();
        }
    }

    fn select_statement(&mut self, statement_index: usize) {
        let tab = self.active_tab_mut();
        tab.selected_pinned_result = None;
        if tab.selected_statement != statement_index {
            tab.selected_statement = statement_index;
            tab.result_table = None;
            tab.result_table_key = None;
            tab.result_table_sub = None;
            tab.selected_cell = None;
            self.record_inspector_row = None;
        }
    }

    pub(super) fn select_pinned_result(&mut self, request_id: RequestId, statement_index: usize) {
        let tab = self.active_tab_mut();
        tab.selected_pinned_result = Some((request_id, statement_index));
        tab.selected_statement = statement_index;
        tab.result_table = None;
        tab.result_table_key = None;
        tab.result_table_sub = None;
        tab.selected_cell = None;
        self.record_inspector_row = None;
    }

    pub(super) fn pin_current_result(&mut self) -> Result<(), ()> {
        let tab = self.active_tab_mut();
        let (Some(request_id), Some(output)) = (tab.output_request, tab.output.clone()) else {
            return Err(());
        };
        let statement_index = tab.selected_statement;
        if tab
            .pinned_results
            .iter()
            .any(|pin| pin.request_id == request_id && pin.statement_index == statement_index)
        {
            return Ok(());
        }
        let sql = tab.statement_sql.get(statement_index).cloned().unwrap_or_default();
        let pin = tab_state::PinnedResult {
            request_id,
            statement_index,
            label: result_state::result_tab_label(&sql, output.statements.get(statement_index).ok_or(())?),
            sql,
            output,
        };
        result_state::pin_result(&mut tab.pinned_results, pin).map_err(|_| ())
    }

    pub(super) fn unpin_result(&mut self, request_id: RequestId, statement_index: usize) {
        let tab = self.active_tab_mut();
        if let Some(index) = tab
            .pinned_results
            .iter()
            .position(|pin| pin.request_id == request_id && pin.statement_index == statement_index)
        {
            result_state::remove_pinned(&mut tab.pinned_results, index);
            if tab.selected_pinned_result == Some((request_id, statement_index)) {
                tab.selected_pinned_result = None;
                tab.result_table = None;
                tab.result_table_key = None;
                tab.result_table_sub = None;
            }
        }
    }

    pub(crate) fn cursor_position(&self, cx: &App) -> (usize, usize) {
        let pos = self.active_tab().editor.read(cx).cursor_position();
        (pos.line as usize + 1, pos.character as usize + 1)
    }

    /// Returns a context-specific status summary when a non-SQL subview (Table Preview
    /// or ER Diagram) is active, or `None` when the SQL editor is active.
    pub(crate) fn subview_status_summary(&self) -> Option<String> {
        if self.shows_history() {
            return Some("User-run history · Not a server log".to_owned());
        }
        if let Some(preview) = self
            .table_preview
            .as_ref()
            .filter(|_| self.schema_diagram_focus.is_none())
        {
            if let Some(staged) = preview.properties.status_summary() {
                return Some(format!("{}.{} · {staged}", preview.schema, preview.table));
            }
            return Some(table_status_summary(preview));
        }
        if self.schema_diagram_focus.is_some() {
            return Some(format!(
                "ER diagram · {}%",
                (self.schema_diagram_zoom * 100.).round() as u32
            ));
        }
        None
    }

    pub(crate) fn is_sidebar_collapsed(&self) -> bool {
        self.sidebar_collapsed
    }

    pub(crate) fn sidebar_width(&self) -> f32 {
        self.sidebar_width
    }

    pub(crate) fn set_sidebar_state(
        &mut self,
        collapsed: bool,
        width: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_collapsed = collapsed;
        if let Some(w) = width {
            let clamped = w.clamp(250.0, 420.0);
            self.sidebar_width = clamped;
            self.sidebar_resizable
                .update(cx, |state, cx| state.resize_panel(0, px(clamped), window, cx));
        }
        cx.notify();
    }

    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        cx.notify();
    }

    pub(crate) fn push_toast(&mut self, level: FeedbackLevel, title: impl Into<String>, detail: impl Into<String>) {
        self.pending_notifications.push((level, title.into(), detail.into()));
    }

    pub(crate) fn take_notifications(&mut self) -> Vec<(FeedbackLevel, String, String)> {
        self.collect_tab_status_toasts();
        std::mem::take(&mut self.pending_notifications)
    }

    fn collect_tab_status_toasts(&mut self) {
        let mut emitted = Vec::new();
        for tab in &self.tabs {
            let status_key = format!("status:{}", tab.id);
            if self.last_observed_outcomes.get(&status_key) != Some(&tab.status) {
                if let Some((level, title)) = classify_tab_status_toast(&tab.status) {
                    emitted.push((level, title.to_owned(), tab.status.clone()));
                }
                self.last_observed_outcomes.insert(status_key, tab.status.clone());
            }
            let err_key = format!("err:{}", tab.id);
            let err_val = tab.error.as_deref().unwrap_or("");
            if self.last_observed_outcomes.get(&err_key).map(String::as_str) != Some(err_val) {
                if err_val.starts_with("Could not export") || err_val.starts_with("Could not prepare export") {
                    emitted.push((FeedbackLevel::Error, "Export failed".to_owned(), err_val.to_owned()));
                }
                self.last_observed_outcomes.insert(err_key, err_val.to_owned());
            }
        }
        self.pending_notifications.extend(emitted);
    }

    pub(crate) fn tab_snapshots(&self, cx: &App) -> (usize, Vec<SavedQueryTab>) {
        let tabs = self
            .tabs
            .iter()
            .map(|tab| SavedQueryTab {
                id: tab.id.clone(),
                title: tab.title.clone(),
                sql: tab.editor.read(cx).value().to_string(),
                selected_schema: tab.query_schema.selected(cx),
                file_path: tab.file_binding.saved_path(),
                query_row_limit: tab.query_row_limit,
            })
            .collect();
        (self.active_tab_index, tabs)
    }

    pub(crate) fn quick_open_tabs(&self, cx: &App) -> Vec<(String, String)> {
        self.tabs
            .iter()
            .map(|tab| (tab.title.clone(), tab.editor.read(cx).value().to_string()))
            .collect()
    }

    pub(crate) fn restore_session_tabs(
        &mut self,
        active_index: usize,
        saved_tabs: &[SavedQueryTab],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if saved_tabs.is_empty() {
            return;
        }
        let driver = self.connection.driver.clone();
        self.tabs[0].title = saved_tabs[0].title.clone();
        self.tabs[0].replace_sql(&saved_tabs[0].sql, window, cx);
        self.tabs[0].set_query_row_limit(saved_tabs[0].query_row_limit, window, cx);
        self.tabs[0].file_binding = sql_file::SqlFileBinding::restore(saved_tabs[0].file_path.as_deref());
        if let Some(path) = &self.tabs[0].file_binding.path {
            self.tabs[0].title = sql_file::sql_file_title(path);
        }
        self.tabs[0].set_driver(&driver, cx);
        for saved in saved_tabs.iter().skip(1) {
            self.add_query_tab(window, cx);
            let tab = self.active_tab_mut();
            tab.title = saved.title.clone();
            tab.replace_sql(&saved.sql, window, cx);
            tab.set_query_row_limit(saved.query_row_limit, window, cx);
            tab.file_binding = sql_file::SqlFileBinding::restore(saved.file_path.as_deref());
            if let Some(path) = &tab.file_binding.path {
                tab.title = sql_file::sql_file_title(path);
            }
            tab.set_driver(&driver, cx);
        }
        self.select_query_tab(active_index.min(self.tabs.len().saturating_sub(1)));
        cx.notify();
    }

    pub(crate) fn try_apply_restored_schemas(
        &mut self,
        saved_tabs: &[SavedQueryTab],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let driver = self.connection.driver.clone();
        let mut all_ready = true;
        for (idx, saved) in saved_tabs.iter().enumerate() {
            let Some(tab) = self.tabs.get_mut(idx) else {
                break;
            };
            if tab.query_schema.schemas.is_none() && tab.query_schema.error.is_none() {
                all_ready = false;
                continue;
            }
            tab.query_schema.ensure_selector(&driver, window, cx);
            if let (Some(target), Some(selector)) = (&saved.selected_schema, &tab.query_schema.selector) {
                let target = target.clone();
                selector.update(cx, |sel, cx| sel.set_selected_value(&target, window, cx));
            }
        }
        all_ready
    }

    pub(crate) fn apply_workbench_intent(
        &mut self,
        intent: WorkbenchIntent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match intent {
            WorkbenchIntent::ToggleSidebar => self.toggle_sidebar(cx),
            WorkbenchIntent::FindInEditor if self.shows_history() => self.focus_history_search(window, cx),
            _ if self.shows_history() && intent.needs_query_tab() => {}
            WorkbenchIntent::FindInEditor => self.find_in_active_editor(window, cx),
            WorkbenchIntent::SaveQueryAs => self.open_save_as_prompt(window, cx),
            WorkbenchIntent::FocusResults => self.focus_active_results(window, cx),
            WorkbenchIntent::ToggleComment => self.toggle_comment_active_tab(window, cx),
            WorkbenchIntent::ToggleBlockComment => {
                self.apply_editor_action(editor_actions::toggle_block_comment, window, cx)
            }
            WorkbenchIntent::Duplicate => self.apply_editor_action(editor_actions::duplicate, window, cx),
            WorkbenchIntent::MoveLineUp => self.apply_editor_action(
                |text, selection| editor_actions::move_lines(text, selection, false),
                window,
                cx,
            ),
            WorkbenchIntent::MoveLineDown => self.apply_editor_action(
                |text, selection| editor_actions::move_lines(text, selection, true),
                window,
                cx,
            ),
            WorkbenchIntent::GoToLine => self.open_go_to_line(window, cx),
            WorkbenchIntent::Uppercase => self.apply_editor_action(
                |text, selection| editor_actions::change_case(text, selection, true),
                window,
                cx,
            ),
            WorkbenchIntent::Lowercase => self.apply_editor_action(
                |text, selection| editor_actions::change_case(text, selection, false),
                window,
                cx,
            ),
            WorkbenchIntent::OpenTable {
                schema: Some(schema),
                name: Some(name),
            } => self.select_sidebar_table(&format!("{schema}.{name}"), window, cx),
            WorkbenchIntent::OpenColumn { schema, table, .. } => {
                self.select_sidebar_table(&format!("{schema}.{table}"), window, cx);
            }
            WorkbenchIntent::OpenWorkspaceFile(path) => self.open_workspace_sql_path(path, cx),
            WorkbenchIntent::OpenTable { .. } => {}
        }
    }

    fn open_save_as_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_as_open = true;
        let current_name = self.saved_query_name.read(cx).value().trim().to_owned();
        if current_name.is_empty() {
            let suggestion = format!("{} copy", self.active_tab().title);
            self.saved_query_name
                .update(cx, |input, cx| input.set_value(&suggestion, window, cx));
        }
        self.saved_query_name.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    pub(crate) fn has_schema_summary(&self) -> bool {
        self.active_tab().query_schema.summary.is_some()
    }

    pub(crate) fn is_running_query(&self) -> bool {
        self.active_tab().running_request.is_some()
    }

    pub(crate) fn has_query_output(&self) -> bool {
        self.active_tab().output.is_some()
    }

    pub(crate) fn has_table_preview_data(&self) -> bool {
        self.table_preview
            .as_ref()
            .is_some_and(|preview| preview.result.is_some())
    }

    pub(crate) fn set_capture_chart_visible(&mut self, visible: bool) {
        self.chart.visible = visible;
    }

    pub(crate) fn run_capture_sql(&mut self, sql: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.active_tab_mut().replace_sql(sql, window, cx);
        self.run_script(cx);
        cx.notify();
    }

    pub(crate) fn open_capture_table_preview(
        &mut self,
        target: (&str, &str),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_table_preview(target.0.to_owned(), target.1.to_owned(), window, cx);
        cx.notify();
    }

    pub(crate) fn set_capture_table_preview_state(
        &mut self,
        editing: bool,
        record: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if record {
            preview.mode = table_data_preview::TablePreviewMode::Record;
            preview.record_view_row = 0;
        } else if editing {
            let (Some(result), Some(info)) = (preview.result.clone(), preview.table_info.clone()) else {
                return;
            };
            let _ = preview.edit.stage_edit(&result, &info, 0, 2, "processing");
            if result.rows.len() > 1 {
                let _ = preview.edit.toggle_rows_delete(&result, &info, &[1]);
            }
            if let Some(row) = result.rows.first() {
                let mut duplicate = row.clone();
                if let Some(id) = duplicate.first_mut() {
                    *id = db_pro_protocol::UiCell::Number("111".to_owned());
                }
                preview.edit.stage_capture_insert(&info.columns, &duplicate);
            }
            preview.mode = table_data_preview::TablePreviewMode::Data;
            preview.edit.begin_edit(0, 1);
            preview.edit.prepare_editor(&result, Some(&info), window, cx);
        }
        preview.table_state = None;
        cx.notify();
    }

    pub(crate) fn capture_activate_table(&mut self, target: (&str, &str), cx: &mut Context<Self>) -> bool {
        let key = (target.0.to_owned(), target.1.to_owned());
        if self.active_table_key().as_ref() == Some(&key) {
            return false;
        }
        let switched = self.activate_table_tab(&key);
        if switched {
            cx.notify();
        }
        switched
    }

    pub(crate) fn open_capture_er_diagram(&mut self, schema: &str, table: &str, cx: &mut Context<Self>) {
        self.open_schema_diagram(schema.to_owned(), table.to_owned());
        cx.notify();
    }

    #[allow(dead_code)]
    pub(crate) fn open_table_ddl_preview(
        &mut self,
        schema: &str,
        table: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_table_preview(schema.to_owned(), table.to_owned(), window, cx);
        if self.active_table_key().as_ref() == Some(&(schema.to_owned(), table.to_owned())) {
            self.set_table_preview_mode(table_data_preview::TablePreviewMode::Ddl);
        }
        cx.notify();
    }

    #[allow(dead_code)]
    pub(crate) fn open_selected_or_first_table_data(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self
            .active_tab()
            .query_schema
            .selected_table(cx)
            .map(|table| (table.schema.clone(), table.name.clone()))
            .or_else(|| self.query_summary_table_pair(0));
        if let Some((schema, table)) = target {
            self.open_table_preview(schema, table, window, cx);
            cx.notify();
        }
    }

    #[allow(dead_code)]
    pub(crate) fn query_summary_table_pair(&self, index: usize) -> Option<(String, String)> {
        let summary = self.active_tab().query_schema.summary.as_deref()?;
        summary_table_pair(summary, index)
    }

    #[allow(dead_code)]
    pub(crate) fn pending_sql_for_request(&self, request_id: RequestId) -> Option<String> {
        running_sql_for_tabs(
            self.tabs
                .iter()
                .map(|tab| (tab.running_request, tab.running_sql.as_str())),
            request_id,
        )
    }
}

fn summary_table_pair(summary: &db_pro_protocol::UiSchemaSummary, index: usize) -> Option<(String, String)> {
    summary
        .table_details
        .iter()
        .filter(|table| !is_internal_schema(&table.schema))
        .nth(index)
        .map(|table| (table.schema.clone(), table.name.clone()))
}

fn running_sql_for_tabs<'a>(
    tabs: impl IntoIterator<Item = (Option<RequestId>, &'a str)>,
    request_id: RequestId,
) -> Option<String> {
    tabs.into_iter()
        .find(|(req, _)| *req == Some(request_id))
        .map(|(_, sql)| sql.to_owned())
}

fn is_internal_schema(schema: &str) -> bool {
    let lower = schema.trim().to_ascii_lowercase();
    lower == "information_schema"
        || lower == "pg_catalog"
        || lower == "pg_toast"
        || lower.starts_with("pg_temp_")
        || lower.starts_with("pg_toast_temp_")
}

fn classify_tab_status_toast(status: &str) -> Option<(FeedbackLevel, &'static str)> {
    if status.starts_with("Exported ") {
        Some((FeedbackLevel::Success, "Export complete"))
    } else if status.starts_with("Copied ") {
        Some((FeedbackLevel::Info, "Copied to clipboard"))
    } else if status == "Saved query" {
        Some((FeedbackLevel::Success, "Query saved"))
    } else if status == "Renamed saved query" {
        Some((FeedbackLevel::Success, "Query renamed"))
    } else if status == "Deleted saved query" {
        Some((FeedbackLevel::Info, "Query deleted"))
    } else if status == "Moved saved query" {
        Some((FeedbackLevel::Info, "Query moved"))
    } else {
        None
    }
}

fn driver_type(driver: &str) -> Option<DriverType> {
    match driver.trim().to_ascii_lowercase().as_str() {
        "postgres" | "postgresql" => Some(DriverType::Postgres),
        "sqlite" => Some(DriverType::SQLite),
        "mysql" => Some(DriverType::Mysql),
        "sql server" | "sqlserver" => Some(DriverType::SqlServer),
        "oracle" => Some(DriverType::Oracle),
        _ => None,
    }
}

pub(super) fn supports_manual_transactions(driver: DriverType) -> bool {
    matches!(
        driver,
        DriverType::Postgres | DriverType::SQLite | DriverType::Mysql | DriverType::SqlServer
    )
}

fn script_bind_error(is_script: bool, bind_count: usize) -> Option<&'static str> {
    (is_script && bind_count > 0).then_some("Run Script cannot bind parameters. Use Run on one statement at a time.")
}

#[cfg(test)]
#[path = "tests/query_workbench_tests.rs"]
mod tests;
