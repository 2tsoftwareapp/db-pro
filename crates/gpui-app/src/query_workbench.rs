use db_pro_core::domain::{
    connection::DriverType,
    query::QueryParam,
    safety::{classify_script_safety_for_driver, split_statements_for_driver, StatementSafety},
    transaction_control::transaction_control,
};
use db_pro_protocol::{
    RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent, UiQueryFolderSummary, UiQueryHistoryEntry,
    UiSavedQuerySummary,
};
use gpui_kit::component::input::InputState;
use gpui_kit::{App, AppContext as _, Context, Entity, Window};

mod completion;
mod document;
mod execution_events;
pub(crate) mod export;
mod extras;
mod formatting;
mod history;
mod keyboard;
mod library_layout;
mod lifecycle;
mod parameters;
mod parameters_view;
mod prediction;
mod result_chart;
mod result_sort;
mod results_view;
mod routine_debug;
mod saved_queries;
mod schema;
mod schema_diagram_view;
mod schema_overview_view;
mod schema_relations_view;
mod schema_view;
mod sidebar_objects;
mod sidebar_view;
mod tab_state;
mod table_data_edit;
mod table_data_edit_actions;
mod table_data_edit_view;
mod table_data_filter;
mod table_data_filter_view;
mod table_data_preview;
mod table_data_preview_view;
mod table_data_structure_view;
mod table_data_table;
mod tabs;
mod tabs_view;
mod view;
use parameters::QueryParameters;
use schema::QuerySchema;
use tab_state::QueryTab;

struct PendingQuery {
    sql: String,
    params: Vec<QueryParam>,
    schema: Option<String>,
}

pub(crate) struct QueryWorkbench {
    bridge: TaskBridgeSender,
    connection: UiConnectionSummary,
    tabs: Vec<QueryTab>,
    active_tab_index: usize,
    close_confirmation: Option<String>,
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
    delete_saved_query_confirmation: Option<UiSavedQuerySummary>,
    saved_queries_error: Option<String>,
    query_history: Option<Vec<UiQueryHistoryEntry>>,
    query_history_request: Option<RequestId>,
    query_history_error: Option<String>,
    query_history_filter: Entity<InputState>,
    query_history_expanded: bool,
    table_preview: Option<table_data_preview::TableDataPreview>,
    show_schema_overview: bool,
    schema_overview_filter: Entity<InputState>,
    sidebar: sidebar_view::SchemaSidebar,
    routine_debug: routine_debug::RoutineDebug,
    /// Text of recently closed tabs, newest last.
    closed_tabs: Vec<String>,
    chart: result_chart::ResultChart,
    prediction: prediction::SqlPrediction,
    extras: extras::Extras,
    schema_diagram_focus: Option<(String, String)>,
    schema_diagram_zoom: f32,
    schema_diagram_pan: schema_diagram_view::pan::DiagramPan,
    schema_diagram_nodes: schema_diagram_view::node_drag::DiagramNodeLayout,
    schema_diagram_layout_load_request: Option<(RequestId, (String, String))>,
    schema_diagram_layout_save_request: Option<RequestId>,
    schema_diagram_error: Option<String>,
}

impl QueryWorkbench {
    pub(crate) fn new(
        bridge: TaskBridgeSender,
        connection: UiConnectionSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let first_tab = QueryTab::new("query-1".to_owned(), "Query 1".to_owned(), "SELECT 1;", window, cx);
        let mut workbench = Self {
            bridge,
            connection,
            tabs: vec![first_tab],
            active_tab_index: 0,
            close_confirmation: None,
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
            delete_saved_query_confirmation: None,
            saved_queries_error: None,
            query_history: None,
            query_history_request: None,
            query_history_error: None,
            query_history_filter: cx.new(|cx| InputState::new(window, cx).placeholder("Filter SQL history")),
            query_history_expanded: false,
            table_preview: None,
            show_schema_overview: false,
            sidebar: sidebar_view::SchemaSidebar::default(),
            routine_debug: routine_debug::RoutineDebug::default(),
            closed_tabs: Vec::new(),
            chart: result_chart::ResultChart::default(),
            prediction: prediction::SqlPrediction::default(),
            extras: extras::Extras::default(),
            schema_overview_filter: cx
                .new(|cx| InputState::new(window, cx).placeholder("Search tables by schema or name")),
            schema_diagram_focus: None,
            schema_diagram_zoom: 1.0,
            schema_diagram_pan: schema_diagram_view::pan::DiagramPan::default(),
            schema_diagram_nodes: schema_diagram_view::node_drag::DiagramNodeLayout::default(),
            schema_diagram_layout_load_request: None,
            schema_diagram_layout_save_request: None,
            schema_diagram_error: None,
        };
        workbench.reload_saved_queries();
        workbench.reload_query_folders();
        workbench.reload_query_history();
        let bridge = workbench.bridge.clone();
        let connection = workbench.connection.clone();
        workbench.active_tab_mut().query_schema.load(&bridge, &connection);
        workbench
    }

    pub(crate) fn on_event(&mut self, event: &UiEvent) -> bool {
        if self.on_prediction_event(event) {
            return true;
        }
        if self.on_routine_debug_event(event) {
            return true;
        }
        if self.on_extras_event(event) {
            return true;
        }
        if self.on_schema_diagram_layout_event(event) {
            return true;
        }
        if self.on_table_preview_event(event) {
            return true;
        }
        if self.tabs.iter_mut().any(|tab| tab.query_schema.on_event(event)) {
            return true;
        }
        if self.on_saved_query_event(event) {
            return true;
        }
        if self.on_query_history_event(event) {
            return true;
        }
        self.on_execution_event(event)
    }

    pub(crate) fn run(&mut self, cx: &App) {
        if self.active_tab().running_request.is_some() {
            return;
        }
        if self.tabs.iter().enumerate().any(|(index, tab)| {
            index != self.active_tab_index && (tab.in_transaction || tab.pending_transaction.is_some())
        }) {
            let tab = self.active_tab_mut();
            tab.error = Some("Another query tab owns an open or pending transaction on this connection.".to_owned());
            tab.status = "Query not run".to_owned();
            return;
        }
        self.clear_output();
        let sql = self.active_tab().editor.read(cx).value().trim().to_owned();
        if sql.is_empty() {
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
            .prepare(&sql, &self.connection.driver, driver)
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
        if classify_script_safety_for_driver(&sql, driver) == Some(StatementSafety::Destructive) {
            let tab = self.active_tab_mut();
            tab.destructive_confirmation = Some(query);
            tab.error = None;
            return;
        }
        self.dispatch(query);
    }

    fn dispatch(&mut self, query: PendingQuery) {
        let request_id = self.bridge.next_request_id();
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
        let command = if query.params.is_empty() {
            UiCommand::RunQueryMulti {
                request_id,
                connection_id: self.connection.id.clone(),
                sql: query.sql,
                schema: query.schema,
                session_id: session_id.clone(),
            }
        } else {
            UiCommand::RunQuery {
                request_id,
                connection_id: self.connection.id.clone(),
                sql: query.sql,
                params: query.params,
                schema: query.schema,
                session_id,
            }
        };
        match self.bridge.send(command) {
            Ok(()) => {
                let tab = self.active_tab_mut();
                tab.running_request = Some(request_id);
                tab.pending_transaction = (!transaction.is_empty()).then_some((request_id, transaction));
                tab.error = None;
                tab.status = "Running…".to_owned();
                tab.output = None;
                tab.output_request = None;
                tab.result_table = None;
                tab.result_table_key = None;
            }
            Err(_) => {
                let tab = self.active_tab_mut();
                tab.settle_transaction(request_id, None, false);
                tab.error = Some("Runtime command channel is closed".to_owned());
                tab.status = "Query not started".to_owned();
            }
        }
    }

    fn clear_output(&mut self) {
        let tab_id = self.active_tab().id.clone();
        self.extras.clear_plan(&tab_id);
        let tab = self.active_tab_mut();
        tab.output = None;
        tab.output_request = None;
        tab.result_table = None;
        tab.result_table_key = None;
    }

    fn confirm_destructive(&mut self) {
        if let Some(query) = self.active_tab_mut().destructive_confirmation.take() {
            self.dispatch(query);
        }
    }

    fn cancel(&mut self) {
        let Some(request_id) = self.active_tab().running_request else {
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
        if tab.selected_statement != statement_index {
            tab.selected_statement = statement_index;
            tab.result_table = None;
            tab.result_table_key = None;
        }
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
