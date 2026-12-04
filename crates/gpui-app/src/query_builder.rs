//! GPUI Kit visual SELECT builder. SQL is returned to the caller and is never executed here.

use db_pro_core::application::DriverDialect;
use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent, UiSchemaSummary};
use gpui_kit::component::{searchable_list::SearchableVec, select::SelectState};
use gpui_kit::{Context, Entity, Window};

mod actions;
mod catalog;
mod clauses_view;
mod confirmations;
mod inputs;
mod model;
mod view;

use catalog::CatalogChoice;
use inputs::BuilderInputs;
use model::QueryDraft;

const CHANNEL_CLOSED: &str = "Runtime command channel is closed";

pub(crate) struct QueryBuilderPanel {
    bridge: TaskBridgeSender,
    connection: UiConnectionSummary,
    schema_request: Option<RequestId>,
    schema_attempted: bool,
    schema: Option<UiSchemaSummary>,
    schema_error: Option<String>,
    schema_selector: Option<Entity<SelectState<SearchableVec<String>>>>,
    catalog: Vec<CatalogChoice>,
    draft: QueryDraft,
    inputs: BuilderInputs,
    sql_preview: String,
    builder_error: Option<String>,
    pending_sql: Option<String>,
    notice: Option<String>,
    pending_change: Option<confirmations::PendingChange>,
}

impl QueryBuilderPanel {
    pub(crate) fn new(bridge: TaskBridgeSender, connection: UiConnectionSummary) -> Self {
        Self {
            bridge,
            connection,
            schema_request: None,
            schema_attempted: false,
            schema: None,
            schema_error: None,
            schema_selector: None,
            catalog: Vec::new(),
            draft: QueryDraft::default(),
            inputs: BuilderInputs::default(),
            sql_preview: String::new(),
            builder_error: None,
            pending_sql: None,
            notice: None,
            pending_change: None,
        }
    }

    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.supported_dialect().is_none()
            || self.schema.is_some()
            || self.schema_request.is_some()
            || self.schema_attempted
        {
            return;
        }
        self.schema_attempted = true;
        self.request_schema(false);
        cx.notify();
    }

    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let handled = match event {
            UiEvent::SchemaLoaded { request_id, schema } if self.schema_request == Some(*request_id) => {
                self.schema_request = None;
                self.schema = Some(schema.clone());
                self.catalog = catalog::choices(schema);
                self.schema_selector = None;
                self.schema_error = None;
                true
            }
            UiEvent::QueryFailed { request_id, message } if self.schema_request == Some(*request_id) => {
                self.schema_request = None;
                self.schema_error = Some(message.clone());
                true
            }
            _ => false,
        };
        if handled {
            cx.notify();
        }
        handled
    }

    /// Returns SQL only after the user selects “Use generated SQL”.
    pub(crate) fn take_sql(&mut self) -> Option<String> {
        self.pending_sql.take()
    }

    fn supported_dialect(&self) -> Option<DriverDialect> {
        match self.connection.driver.trim().to_ascii_lowercase().as_str() {
            "postgres" | "postgresql" => Some(DriverDialect::from_name("PostgreSQL")),
            "sqlite" => Some(DriverDialect::from_name("SQLite")),
            _ => None,
        }
    }

    fn request_schema(&mut self, force_refresh: bool) {
        if self.schema_request.is_some() || self.supported_dialect().is_none() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        match self.bridge.send(UiCommand::IntrospectSchema {
            request_id,
            connection_id: self.connection.id.clone(),
            force_refresh,
            invalidate_cache: force_refresh,
        }) {
            Ok(()) => {
                self.schema_request = Some(request_id);
                self.schema_error = None;
            }
            Err(_) => self.schema_error = Some(CHANNEL_CLOSED.to_owned()),
        }
    }

    fn refresh_preview(&mut self) {
        self.pending_sql = None;
        if self.draft.is_empty() {
            self.sql_preview.clear();
            self.builder_error = None;
            return;
        }
        let Some(dialect) = self.supported_dialect() else {
            self.sql_preview.clear();
            return;
        };
        match self.draft.generate_sql(&dialect) {
            Ok(sql) => {
                self.sql_preview = sql;
                self.builder_error = None;
            }
            Err(error) => {
                self.sql_preview.clear();
                self.builder_error = Some(error);
            }
        }
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.inputs.ensure(window, cx);
    }
}
