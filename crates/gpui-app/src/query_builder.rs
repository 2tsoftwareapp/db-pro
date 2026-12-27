//! GPUI Kit visual SELECT builder. Generated SQL is normally just handed back
//! to the caller, but the Review step can also run it once directly (typed
//! placeholder values bound for that single run, nothing auto-executed).

use db_pro_core::application::DriverDialect;
use db_pro_protocol::{
    RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent, UiQueryResult, UiSchemaSummary,
};
use gpui_kit::component::{searchable_list::SearchableVec, select::SelectState};
use gpui_kit::{Context, Entity, Window};

mod actions;
mod catalog;
mod clauses_view;
mod confirmations;
mod inputs;
mod model;
mod review;
mod view;

use catalog::CatalogChoice;
use inputs::BuilderInputs;
use model::QueryDraft;
use review::ReviewInputs;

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
    review_open: bool,
    review_inputs: ReviewInputs,
    run_request: Option<RequestId>,
    run_result: Option<UiQueryResult>,
    run_error: Option<String>,
}

impl QueryBuilderPanel {
    pub(crate) fn is_busy(&self) -> bool {
        self.run_request.is_some() || self.schema_request.is_some()
    }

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
            review_open: false,
            review_inputs: ReviewInputs::default(),
            run_request: None,
            run_result: None,
            run_error: None,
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
            UiEvent::QueryCompleted { request_id, result, .. } if self.run_request == Some(*request_id) => {
                self.run_request = None;
                self.run_result = Some(result.clone());
                self.run_error = None;
                true
            }
            UiEvent::QueryFailed { request_id, message } if self.run_request == Some(*request_id) => {
                self.run_request = None;
                self.run_result = None;
                self.run_error = Some(message.clone());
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

    /// Deterministic state for the headless capture harness: a FROM + JOIN
    /// draft with ticked columns, a typed WHERE filter, and the review step
    /// open, so a screenshot shows every new builder control at once.
    pub(crate) fn seed_capture(&mut self, cx: &mut Context<Self>) {
        self.draft = model::QueryDraft::default();
        self.draft.table = Some(model::BuilderTable {
            schema: "main".to_owned(),
            name: "orders".to_owned(),
            alias: "o".to_owned(),
        });
        self.draft.joins.push(model::BuilderJoin {
            table: model::BuilderTable {
                schema: "main".to_owned(),
                name: "customers".to_owned(),
                alias: "c".to_owned(),
            },
            left_alias: "o".to_owned(),
            left_column: "customer_id".to_owned(),
            right_alias: "c".to_owned(),
            right_column: "id".to_owned(),
        });
        self.draft.select_star = false;
        self.draft.columns = vec![
            model::BuilderColumn {
                table_alias: "o".to_owned(),
                column: "id".to_owned(),
                alias: None,
                aggregate: None,
            },
            model::BuilderColumn {
                table_alias: "c".to_owned(),
                column: "name".to_owned(),
                alias: None,
                aggregate: None,
            },
            model::BuilderColumn {
                table_alias: "o".to_owned(),
                column: "status".to_owned(),
                alias: None,
                aggregate: None,
            },
        ];
        self.draft.predicates.push(model::BuilderPredicate {
            left_alias: "o".to_owned(),
            left_column: "status".to_owned(),
            op: "=".to_owned(),
            value: "paid".to_owned(),
            is_null_check: false,
        });
        self.draft.order_by.push(model::BuilderOrder {
            alias: "o".to_owned(),
            column: "id".to_owned(),
            descending: false,
        });
        self.draft.limit = Some(100);
        self.refresh_preview();
        self.review_open = true;
        cx.notify();
    }
}
