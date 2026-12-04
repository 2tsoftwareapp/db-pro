//! Schema drift and keyed row comparison with SQL preview and editor handoff.

use db_pro_core::application::{MigrationPlanner, placeholder_remains};
use db_pro_core::domain::migration::{MigrationPlan, MigrationRisk};
use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent, UiSchemaSummary};
use gpui_kit::Context;

mod data;
mod snapshot;
mod view;

use data::DataCompare;
use snapshot::{SchemaComparison, SchemaSnapshot};

const CHANNEL_CLOSED: &str = "Runtime command channel is closed.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum SchemaRequest {
    Load,
    Compare,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Confirmation {
    ReplaceSnapshot,
    MigrationSql,
    DataSql,
}

pub(crate) struct SchemaComparePanel {
    bridge: TaskBridgeSender,
    connection: UiConnectionSummary,
    started: bool,
    schema_request: Option<(RequestId, SchemaRequest)>,
    schema: Option<UiSchemaSummary>,
    schema_error: Option<String>,
    snapshot: Option<SchemaSnapshot>,
    comparison: Option<SchemaComparison>,
    migration: Option<MigrationPlan>,
    data: DataCompare,
    confirmation: Option<Confirmation>,
    pending_sql: Option<String>,
}

impl SchemaComparePanel {
    pub(crate) fn new(bridge: TaskBridgeSender, connection: UiConnectionSummary) -> Self {
        Self {
            bridge,
            connection,
            started: false,
            schema_request: None,
            schema: None,
            schema_error: None,
            snapshot: None,
            comparison: None,
            migration: None,
            data: DataCompare::default(),
            confirmation: None,
            pending_sql: None,
        }
    }

    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.started || provider(&self.connection).is_none() {
            return;
        }
        self.started = true;
        self.request_schema(SchemaRequest::Load);
        self.data.load_connections(&self.bridge);
        cx.notify();
    }

    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let handled = match event {
            UiEvent::SchemaLoaded { request_id, schema }
                if self.schema_request.is_some_and(|(id, _)| id == *request_id) =>
            {
                if let Some((_, SchemaRequest::Compare)) = self.schema_request.take() {
                    self.comparison = self.snapshot.as_ref().map(|snapshot| snapshot.compare(schema));
                }
                self.schema = Some(schema.clone());
                true
            }
            UiEvent::QueryFailed { request_id, message }
                if self.schema_request.is_some_and(|(id, _)| id == *request_id) =>
            {
                self.schema_request = None;
                self.schema_error = Some(message.clone());
                true
            }
            _ => self.data.on_event(event, &self.connection.id),
        };
        if handled {
            cx.notify();
        }
        handled
    }

    /// Returns the SQL queued for the editor by an explicit user action.
    pub(crate) fn take_sql(&mut self) -> Option<String> {
        self.pending_sql.take()
    }

    fn request_schema(&mut self, purpose: SchemaRequest) {
        if self.schema_request.is_some() || provider(&self.connection).is_none() {
            return;
        }
        self.schema_error = None;
        if purpose == SchemaRequest::Compare {
            if self.snapshot.is_none() {
                return;
            }
            self.clear_comparison();
        }
        let request_id = self.bridge.next_request_id();
        let force_refresh = purpose == SchemaRequest::Compare;
        match self.bridge.send(UiCommand::IntrospectSchema {
            request_id,
            connection_id: self.connection.id.clone(),
            force_refresh,
            invalidate_cache: force_refresh,
        }) {
            Ok(()) => self.schema_request = Some((request_id, purpose)),
            Err(_) => self.schema_error = Some(CHANNEL_CLOSED.to_owned()),
        }
    }

    fn request_snapshot(&mut self) {
        if self.snapshot.is_some() {
            self.confirmation = Some(Confirmation::ReplaceSnapshot);
        } else {
            self.capture_snapshot();
        }
    }

    fn capture_snapshot(&mut self) {
        if let Some(schema) = &self.schema {
            self.snapshot = Some(SchemaSnapshot::new(schema));
            self.clear_comparison();
        }
    }

    fn clear_comparison(&mut self) {
        self.comparison = None;
        self.migration = None;
        self.confirmation = None;
        self.pending_sql = None;
    }

    fn generate_migration(&mut self) {
        self.pending_sql = None;
        self.migration = self
            .snapshot
            .as_ref()
            .zip(self.comparison.as_ref().filter(|diff| diff.migration_blocker.is_none()))
            .zip(provider(&self.connection))
            .map(|((snapshot, comparison), driver)| snapshot.migration_to(comparison, driver));
    }

    fn migration_sql(&self) -> Option<String> {
        let plan = self.migration.as_ref()?;
        let sql = MigrationPlanner::preview_sql(plan, false);
        (!sql.trim().is_empty() && !placeholder_remains(&sql)).then_some(sql)
    }

    fn request_migration_sql(&mut self) {
        if self.migration.as_ref().is_some_and(|plan| {
            plan.operations
                .iter()
                .any(|op| op.provider_supported && op.risk == MigrationRisk::Destructive)
        }) {
            self.confirmation = Some(Confirmation::MigrationSql);
        } else {
            self.pending_sql = self.migration_sql();
        }
    }

    fn accept_confirmation(&mut self, expected: Confirmation) {
        if self.confirmation != Some(expected) {
            return;
        }
        self.confirmation = None;
        match expected {
            Confirmation::ReplaceSnapshot => self.capture_snapshot(),
            Confirmation::MigrationSql => self.pending_sql = self.migration_sql(),
            Confirmation::DataSql => self.pending_sql = self.data.sync_sql(),
        }
    }
}

fn provider(connection: &UiConnectionSummary) -> Option<&'static str> {
    match connection.driver.trim().to_ascii_lowercase().as_str() {
        "postgresql" | "postgres" => Some("PostgreSQL"),
        "sqlite" => Some("SQLite"),
        _ => None,
    }
}

fn connection_label(connection: &UiConnectionSummary) -> String {
    format!("{} ({}, {})", connection.name, connection.database, connection.id)
}

fn qualified(schema: &str, name: &str) -> String {
    if schema.is_empty() {
        format!("{name:?}")
    } else {
        format!("{schema:?}.{name:?}")
    }
}
