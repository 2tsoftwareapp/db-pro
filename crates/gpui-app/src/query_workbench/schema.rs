use db_pro_core::domain::{capabilities::DatabaseCapabilities, connection::DriverType};
use db_pro_protocol::{TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent};
use gpui_kit::component::{
    searchable_list::SearchableVec,
    select::{SelectEvent, SelectState},
    IndexPath,
};
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};
use std::rc::Rc;

use super::{driver_type, QueryWorkbench};

#[derive(Default)]
pub(super) struct QuerySchema {
    pub(super) request_id: Option<db_pro_protocol::RequestId>,
    pub(super) schemas: Option<Vec<String>>,
    pub(super) summary: Option<Rc<db_pro_protocol::UiSchemaSummary>>,
    pub(super) selector: Option<Entity<SelectState<SearchableVec<String>>>>,
    /// The picker from before a refresh, kept until its choice moves to the new one.
    stale_selector: Option<Entity<SelectState<SearchableVec<String>>>>,
    selector_subscription: Option<Subscription>,
    pub(super) table_selector: Option<Entity<SelectState<SearchableVec<String>>>>,
    pub(super) error: Option<String>,
}

impl QuerySchema {
    pub(super) fn load(&mut self, bridge: &TaskBridgeSender, connection: &UiConnectionSummary) {
        self.request(bridge, connection, false);
    }

    /// Bypasses the runtime's schema cache after objects changed outside this session.
    pub(super) fn reload(&mut self, bridge: &TaskBridgeSender, connection: &UiConnectionSummary) {
        if self.request_id.is_none() {
            self.error = None;
            self.request(bridge, connection, true);
        }
    }

    fn request(&mut self, bridge: &TaskBridgeSender, connection: &UiConnectionSummary, force: bool) {
        let request_id = bridge.next_request_id();
        if bridge
            .send(UiCommand::IntrospectSchema {
                request_id,
                connection_id: connection.id.clone(),
                force_refresh: force,
                invalidate_cache: force,
            })
            .is_ok()
        {
            self.request_id = Some(request_id);
        } else {
            self.error = Some("Runtime command channel is closed".to_owned());
        }
    }

    pub(super) fn on_event(&mut self, event: &UiEvent) -> bool {
        match event {
            UiEvent::SchemaLoaded { request_id, schema } if self.request_id == Some(*request_id) => {
                self.request_id = None;
                self.schemas = Some(schema.schemas.clone());
                self.summary = Some(Rc::new(schema.clone()));
                self.stale_selector = self.selector.take();
                self.selector_subscription = None;
                self.table_selector = None;
                self.error = None;
                true
            }
            UiEvent::QueryFailed { request_id, message } if self.request_id == Some(*request_id) => {
                self.request_id = None;
                self.error = Some(message.clone());
                true
            }
            _ => false,
        }
    }

    pub(super) fn ensure_selector(&mut self, driver: &str, window: &mut Window, cx: &mut Context<QueryWorkbench>) {
        if self.selector.is_some() {
            return;
        }
        let Some(schemas) = self.schemas.as_ref().filter(|schemas| !schemas.is_empty()) else {
            return;
        };
        if !supports_query_schema(driver) && schemas.len() <= 1 {
            return;
        }
        // A refresh keeps the picked schema, or "All schemas" when that was picked.
        let selected = match self.stale_selector.take() {
            Some(previous) => previous
                .read(cx)
                .selected_value()
                .and_then(|picked| schemas.iter().position(|schema| schema == picked)),
            None => default_schema_index(schemas, driver),
        }
        .map(IndexPath::new);
        let schemas = schemas.clone();
        let selector =
            cx.new(|cx| SelectState::new(SearchableVec::new(schemas), selected, window, cx).searchable(true));
        let subscription = cx.subscribe(&selector, |this, _, event: &SelectEvent<SearchableVec<String>>, cx| {
            if matches!(event, SelectEvent::Confirm(_)) {
                this.sidebar.expanded_schemas = None;
                cx.notify();
            }
        });
        self.selector = Some(selector);
        self.selector_subscription = Some(subscription);
    }

    pub(super) fn active_schema_label(&self, cx: &App) -> String {
        if self.request_id.is_some() {
            return "Loading schema…".to_owned();
        }
        if let Some(selected) = self.selected(cx) {
            return selected;
        }
        if self.schemas.as_ref().is_some_and(|schemas| schemas.len() > 1) {
            return "All schemas".to_owned();
        }
        if let Some(single) = self.schemas.as_ref().and_then(|schemas| schemas.first()) {
            return single.clone();
        }
        if let Some(first_table) = self.summary.as_ref().and_then(|summary| summary.table_details.first()) {
            return first_table.schema.clone();
        }
        "Load schema".to_owned()
    }

    pub(super) fn selected(&self, cx: &App) -> Option<String> {
        self.selector
            .as_ref()
            .and_then(|selector| selector.read(cx).selected_value().cloned())
    }

    pub(super) fn available_schemas(&self) -> &[String] {
        self.schemas.as_deref().unwrap_or(&[])
    }

    pub(super) fn set_selected_schema(&self, schema: &str, window: &mut Window, cx: &mut Context<QueryWorkbench>) {
        if let Some(selector) = &self.selector {
            let value = schema.to_owned();
            selector.update(cx, |sel, cx| sel.set_selected_value(&value, window, cx));
        }
    }

    pub(super) fn ensure_table_selector(&mut self, window: &mut Window, cx: &mut Context<QueryWorkbench>) {
        if self.table_selector.is_some() {
            return;
        }
        let Some(summary) = &self.summary else {
            return;
        };
        let tables = summary
            .table_details
            .iter()
            .map(|table| format!("{}.{}", table.schema, table.name))
            .collect::<Vec<_>>();
        if tables.is_empty() {
            return;
        }
        self.table_selector =
            Some(cx.new(|cx| SelectState::new(SearchableVec::new(tables), None, window, cx).searchable(true)));
    }

    pub(super) fn selected_table(&self, cx: &App) -> Option<&db_pro_protocol::UiTableSummary> {
        let selected = self
            .table_selector
            .as_ref()
            .and_then(|selector| selector.read(cx).selected_value().cloned())?;
        self.summary
            .as_ref()?
            .table_details
            .iter()
            .find(|table| format!("{}.{}", table.schema, table.name) == selected)
    }
}

fn default_schema_index(schemas: &[String], driver: &str) -> Option<usize> {
    schemas
        .iter()
        .position(|schema| schema.eq_ignore_ascii_case("public"))
        .or_else(|| (schemas.len() == 1 || driver_type(driver) == Some(DriverType::Oracle)).then_some(0))
}

fn supports_query_schema(driver: &str) -> bool {
    driver_type(driver).is_some_and(|driver| {
        matches!(driver, DriverType::Postgres | DriverType::Oracle)
            && DatabaseCapabilities::for_driver(driver).schema.schemas
    })
}

#[cfg(test)]
#[path = "tests/schema_tests.rs"]
mod tests;
